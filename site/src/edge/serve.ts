import { getMarkdownPath, getPagePath, paths } from '../paths.ts';
import { pageHeaders } from './headers.ts';
import { prefersMarkdown } from './negotiate.ts';

/** Where the response comes from. The Worker supplies both. */
export interface Origin {
  /** The file at the address which was asked for. */
  next(): Promise<Response>;
  /** Another file of the same site. */
  fetch(url: URL): Promise<Response>;
}

/** Files whose type a server can't tell from their name. */
const contentTypes = new Map([
  ['/.well-known/ai-catalog.json', 'application/ai-catalog+json'],
  ['/.well-known/ard.json', 'application/ai-catalog+json'],
  ['/.well-known/agent-skills/index.json', 'application/json'],
  [paths.openSearch, 'application/opensearchdescription+xml'],
]);

const typesByExtension = new Map([
  ['.md', 'text/markdown; charset=utf-8'],
  ['.txt', 'text/plain; charset=utf-8'],
]);

/** Serve a page as HTML, or as its Markdown copy when the client prefers it. */
export async function serve(request: Request, origin: Origin): Promise<Response> {
  const url = new URL(request.url);
  const isPage = url.pathname.endsWith('/');
  if (isPage && prefersMarkdown(request.headers.get('Accept'))) {
    const copyPath = getMarkdownPath(url.pathname);
    const copy = await origin.fetch(new URL(copyPath, url));
    if (copy.status !== 404) return addHeaders(copy, url.pathname, copyPath);
  }
  return addHeaders(await origin.next(), url.pathname, url.pathname);
}

/**
 * @param pathname The address which was asked for.
 * @param served The file which answers it.
 */
function addHeaders(asset: Response, pathname: string, served: string) {
  const response = new Response(asset.body, asset);
  for (const [name, value] of Object.entries(pageHeaders)) response.headers.set(name, value);
  if (contentTypes.has(served) || served.startsWith('/.well-known/'))
    // Clients which run in a browser look these up from other sites.
    response.headers.set('Access-Control-Allow-Origin', '*');
  if (pathname.endsWith('/')) response.headers.append('Vary', 'Accept');
  // These repeat other pages, so search engines should list none of them.
  if (served.endsWith('/llms-full.txt')) response.headers.set('X-Robots-Tag', 'noindex');
  // Anything else is the 404 page, which is HTML and no copy of a page.
  if (asset.ok) describeFile(response.headers, served);
  // Their names change with their contents. A 404 must not last, and a 304 must keep the lifetime.
  if (pathname.startsWith('/_astro/') && (asset.ok || asset.status === 304))
    response.headers.set('Cache-Control', 'public, max-age=31536000, immutable');
  return response;
}

function describeFile(headers: Headers, served: string) {
  const extension = /\.\w+$/.exec(served)?.[0] ?? '';
  const contentType = contentTypes.get(served) ?? typesByExtension.get(extension);
  if (contentType) headers.set('Content-Type', contentType);
  // Search engines should list the page, and not its copy.
  if (served.endsWith('.md') && !served.startsWith('/.well-known/'))
    headers.set('Link', `<${getPagePath(served)}>; rel="canonical"`);
}
