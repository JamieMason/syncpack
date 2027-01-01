import { defineRouteMiddleware, type StarlightRouteData } from '@astrojs/starlight/route-data';
import { getMarkdownPath } from '../paths.ts';
import { splitFirstSentence } from '../sentence.ts';
import { site } from '../site.ts';
import { cardSize, getCardPath } from '../social/card-size.ts';
import { stripMarkdown } from '../text.ts';
import { getMembers, requireDocPage } from './find-page.ts';
import { describeCard } from './image-alt.ts';
import { getLastChanged } from './last-changed.ts';
import { getSearchTitle } from './search-title.ts';
import { getStructuredData } from './structured-data.ts';
import { getTrail } from './trail.ts';

/** Fill in the parts of each page's head which depend on its address. */
export const onRequest = defineRouteMiddleware(async context => {
  const { head, entry } = context.locals.starlightRoute;
  // The page for a missing address is kept out of search, and `/404/` redirects.
  if (entry.id === '404') {
    removeTag(head, tag => tag.attrs?.rel === 'canonical');
    removeTag(head, tag => tag.attrs?.property === 'og:url');
    return;
  }

  const origin = context.site;
  if (!origin) throw new Error('Set `site` in astro.config.mjs');
  const page = await requireDocPage(context.url.pathname);
  // The page shows code in its opening. Search results can't.
  const description = stripMarkdown(page.description);
  const toUrl = (path: string) => new URL(path, origin).href;
  const url = toUrl(page.path);
  const lastChanged = getLastChanged(page.sources);
  const structuredData = getStructuredData({
    page,
    description,
    lastChanged,
    trail: getTrail(page),
    members: await getMembers(page),
    toUrl,
  });

  const searchTitle = getSearchTitle(page);
  setTitle(head, searchTitle);
  const set = (matches: Matcher, name: string, value: string) => setAttribute(head, matches, name, value);
  // A link preview shows the site's name beside the title already.
  set(tag => tag.attrs?.property === 'og:title', 'content', searchTitle.replace(/ \| [^|]*$/, ''));
  set(tag => tag.attrs?.name === 'description', 'content', description);
  set(tag => tag.attrs?.property === 'og:description', 'content', description);
  set(tag => tag.attrs?.rel === 'canonical', 'href', url);
  set(tag => tag.attrs?.property === 'og:url', 'content', url);
  set(tag => tag.attrs?.property === 'og:locale', 'content', site.language.replace('-', '_'));
  head.push(
    // Without this, Google may show only a thumbnail of the social image.
    meta({ name: 'robots', content: 'max-image-preview:large' }),
    link({
      rel: 'alternate',
      type: 'text/markdown',
      href: getMarkdownPath(page.path),
    }),
    ...(lastChanged ? [meta({ property: 'article:modified_time', content: lastChanged })] : []),
    meta({ property: 'og:image', content: toUrl(getCardPath(page.path)) }),
    meta({ property: 'og:image:type', content: 'image/png' }),
    meta({ property: 'og:image:width', content: String(cardSize.width) }),
    meta({ property: 'og:image:height', content: String(cardSize.height) }),
    meta({
      property: 'og:image:alt',
      content: describeCard(stripMarkdown(page.title), splitFirstSentence(description)[0]),
    }),
    {
      tag: 'script',
      attrs: { type: 'application/ld+json' },
      content: JSON.stringify(structuredData).replaceAll('<', '\\u003c'),
    },
  );
});

type Head = StarlightRouteData['head'];
type Matcher = (tag: Head[number]) => boolean;

const link = (attrs: Record<string, string>) => ({
  tag: 'link' as const,
  attrs,
  content: '',
});
const meta = (attrs: Record<string, string>) => ({
  tag: 'meta' as const,
  attrs,
  content: '',
});

function setTitle(head: Head, title: string) {
  const tag = head.find(candidate => candidate.tag === 'title');
  if (!tag) throw new Error('Starlight no longer adds a title');
  tag.content = title;
}

function removeTag(head: Head, matches: Matcher) {
  const index = head.findIndex(matches);
  if (index < 0) throw new Error('Starlight no longer adds the tag to remove');
  head.splice(index, 1);
}

function setAttribute(head: Head, matches: Matcher, name: string, value: string) {
  const tag = head.find(matches);
  if (!tag?.attrs) throw new Error(`Starlight no longer adds the tag for ${name}`);
  tag.attrs[name] = value;
}
