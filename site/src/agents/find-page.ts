import { publicOrigin } from '../origin.ts';
import { paths, toSlug } from '../paths.ts';
import type { SearchEntry } from '../search/search.ts';

type Found =
  | { kind: 'page'; path: string; hash: string }
  /** Several pages share the name. */
  | { kind: 'choice'; entries: SearchEntry[] }
  /** A name which no page has, and which can't be a path either. */
  | { kind: 'missing' }
  | { kind: 'other-site' };

const markdownSuffix = /\.md$/i;
const separators = /[^a-z0-9]/g;
// Links the browser follows. Others, such as `workspace:*`, are names.
const linkSchemes = new Set(['http:', 'https:', 'javascript:', 'data:', 'mailto:']);
// The Markdown copies link here, and a preview of the site serves the same paths.
const publicSite = new URL(import.meta.env?.SITE ?? publicOrigin);
// Such as `syncpack.dev/command/fix/`, a link without its scheme.
const bareLink = new RegExp(`^(?:www\\.)?${publicSite.host.replaceAll('.', '\\.')}(?=[/?#]|$)`, 'i');

const page = (path: string, hash = ''): Found => ({ kind: 'page', path, hash });
const squash = (text: string) => text.toLowerCase().replace(separators, '');
const lastSegment = (path: string) => path.split('/').filter(Boolean).at(-1) ?? '';

/** A name such as `Highest Semver` or `fix.md`, rather than a path or a link. */
export const isName = (reference: string) =>
  !reference.includes('/') && !linkSchemes.has(URL.parse(reference)?.protocol ?? '');

/**
 * Turn whatever an agent has to hand into a page: a path, a link from another
 * page, a title such as `DiffersToPin`, `fix` or `Highest Semver`, or the last
 * part of a path such as `migrate-v15`. The page may not exist.
 */
export function findPage(given: string, entries: readonly SearchEntry[], origin: string): Found {
  const reference = bareLink.test(given) ? `${publicSite.protocol}//${given}` : given;
  if (isName(reference)) {
    const named = findByName(squash(reference.replace(markdownSuffix, '')), entries);
    const [only] = named;
    if (only && named.length === 1) return page(only.path);
    if (only) return { kind: 'choice', entries: named };
    if (URL.canParse(reference)) return { kind: 'missing' };
  }
  const url = URL.parse(reference, `${origin}/`);
  if (!url || !isThisSite(url, origin)) return { kind: 'other-site' };
  const slug = toSlug(url.pathname.replace(markdownSuffix, ''));
  return page(slug && slug !== 'index' ? `/${slug}/` : paths.home, url.hash);
}

/** A title wins over the last part of a path, so `fix` is the command. */
function findByName(name: string, entries: readonly SearchEntry[]) {
  if (!name) return [];
  const titled = entries.filter(({ title }) => squash(title) === name);
  return titled.length > 0 ? titled : entries.filter(({ path }) => squash(lastSegment(path)) === name);
}

function isThisSite(url: URL, origin: string) {
  if (url.origin === origin) return true;
  const isWebLink = url.protocol === 'http:' || url.protocol === 'https:';
  return isWebLink && url.port === publicSite.port && url.hostname.replace(/^www\./, '') === publicSite.hostname;
}
