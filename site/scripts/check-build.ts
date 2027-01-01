import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { type HTMLElement, parse } from 'node-html-parser';
import { isHeadSorted } from '../src/page/head-order.ts';
import { maxTitleLength } from '../src/page/search-title.ts';

const minimumRoutes = 2;
const minimumTitleLength = 30;
const buildDirectory = join(import.meta.dirname, '../dist');

/** Something the page describes in schema.org terms. */
type Thing = Record<string, unknown>;

interface Page {
  path: string;
  title: string;
  description: string;
  canonicalPath: string;
  ids: string[];
  links: { path: string; id: string }[];
  things: Thing[];
  problems: string[];
}

const origin = readOrigin();
const pages = new Map(
  findFiles(file => file.endsWith('index.html'))
    .map(file => readPage(file))
    .map(page => [page.path, page]),
);
const problems = [
  ...[...pages.values()].flatMap(page => page.problems.map(problem => `${page.path} ${problem}`)),
  ...findBrokenLinks(),
  ...findBrokenBreadcrumbs(),
  ...findPagesWithFewRoutes(),
  ...findDuplicates('title'),
  ...findDuplicates('description'),
  ...checkSitemap(),
  ...findBrokenAgentLinks(),
  ...findDifferentCatalogues(),
  ...checkMissingPage(),
];

if (problems.length > 0) {
  console.error(problems.slice(0, 50).join('\n'));
  console.error(`\n${problems.length === 1 ? '1 problem' : `${problems.length} problems`} in ${pages.size} pages.`);
  process.exit(1);
}
console.log(`Checked links, routes and metadata in ${pages.size} pages.`);

function findFiles(isWanted: (file: string) => boolean) {
  return readdirSync(buildDirectory, {
    recursive: true,
    encoding: 'utf8',
  }).filter(isWanted);
}

function readPage(file: string): Page {
  const path = `/${file.replace(/index\.html$/, '')}`;
  const html = readBuildFile(file);
  const root = parse(html, {
    blockTextElements: { script: true, style: false, pre: false },
  });
  const getAttribute = (selector: string, name: string) => root.querySelector(selector)?.getAttribute(name) ?? '';
  const canonical = getAttribute('link[rel="canonical"]', 'href');
  const ids = root.querySelectorAll('[id]').map(({ id }) => id);
  const things = readStructuredData(root);
  const page: Page = {
    path,
    title: root.querySelector('title')?.text ?? '',
    description: getAttribute('meta[name="description"]', 'content'),
    canonicalPath: getPathname(canonical),
    ids,
    links: readLinks(root, path),
    things,
    problems: [],
  };
  const requireThat = (isMet: boolean, problem: string) => {
    if (!isMet) page.problems.push(problem);
  };
  requireThat(html.trimEnd().endsWith('</html>'), 'has tags after </html>');
  requireThat(isHeadSorted(html), 'has its head in a slow order');
  // The parser reads what is inside a code block as text, so look for both.
  // The menu sets lists of names, such as commands, in the code font too.
  const usesCodeFont = root.querySelector('code, pre, .menu .code a, aside .code a') !== null;
  requireThat(
    root.querySelectorAll('link[rel=preload][as=font]').length === (usesCodeFont ? 2 : 1),
    'preloads a font it does not use, or finds one late',
  );
  // The content security policy runs no inline script but these two kinds of data.
  requireThat(
    root.querySelector('script:not([src], [type="application/ld+json"], [type="speculationrules"])') === null,
    'has an inline script, which the security policy blocks',
  );
  requireThat(
    root.querySelector('script[src]:not([fetchpriority=low])') === null,
    'has a script which competes with what the page needs to appear',
  );
  requireThat(page.title.length >= minimumTitleLength, 'has a title which says too little in search results');
  requireThat(page.title.length <= maxTitleLength, 'has a title which search results cut off');
  requireThat(page.description !== '', 'has no description');
  const headings = root.querySelectorAll('h1, h2, h3, h4, h5, h6');
  requireThat(root.querySelectorAll('h1').length === 1, 'needs one h1');
  requireThat(headings[0]?.tagName === 'H1', 'has a heading before its title');
  requireThat(
    headings.every(({ text }) => text.trim() !== ''),
    'has an empty heading',
  );
  requireThat(!hasSkippedLevel(headings), 'skips a heading level');
  requireThat(
    root.querySelectorAll('svg').every(svg => svg.hasAttribute('width') && svg.hasAttribute('height')),
    'has an icon without a size, which fills the page when styles are off',
  );
  requireThat(root.querySelectorAll('main').length === 1, 'needs one main');
  requireThat(new Set(ids).size === ids.length, `repeats an id: ${findRepeated(ids)}`);
  const copy = getAttribute('link[type="text/markdown"]', 'href');
  // A page which isn't committed yet has no date.
  const dateModified = things[0]?.dateModified;
  const dateLine = dateModified ? `last_updated: ${dateModified}\n` : '';
  requireThat(
    copy !== '' && isFile(copy) && readBuildFile(copy).startsWith(`---\nurl: ${canonical}\n${dateLine}---\n`),
    'has no Markdown copy with its address and date',
  );
  requireThat(getAttribute('.page-bar a[type="text/markdown"]', 'href') === copy, 'has no link to its Markdown copy');
  const image = getAttribute('meta[property="og:image"]', 'content');
  requireThat(image !== '' && isFile(getPathname(image)), 'has no social image');
  requireThat(
    getAttribute('.updated time', 'datetime') === (things[0]?.dateModified ?? ''),
    'shows a date which differs from its data',
  );
  requireThat(
    root.querySelectorAll('[itemid]').every(item => item.getAttribute('itemid') === things[0]?.['@id']),
    'marks up questions which belong to no page in its data',
  );
  requireThat(hasMatchingBreadcrumb(root, things), 'has a breadcrumb which differs from its data');
  requireThat(
    things[0]?.['@type'] !== 'CollectionPage' || hasItems(things[0].mainEntity),
    'is a collection of no pages in its data',
  );
  const unresolved = findUnresolvedIds(things);
  requireThat(unresolved.length === 0, `refers to ${unresolved.join(', ')}, which it never describes`);
  return page;
}

function readBuildFile(path: string) {
  return readFileSync(join(buildDirectory, path), 'utf8');
}

function isFile(path: string) {
  return statSync(join(buildDirectory, path), { throwIfNoEntry: false })?.isFile() ?? false;
}

function isServed(path: string) {
  return isFile(path.endsWith('/') ? `${path}index.html` : path);
}

/** Full addresses on the site start with the one its home page gives itself. */
function readOrigin() {
  const canonical = parse(readBuildFile('index.html')).querySelector('link[rel="canonical"]')?.getAttribute('href');
  if (!canonical) throw new Error('The home page has no canonical address to check full links against');
  return new URL(canonical).origin;
}

function hasSkippedLevel(headings: readonly HTMLElement[]) {
  const levels = headings.map(({ tagName }) => Number(tagName.slice(1)));
  return levels.some((level, index) => level > (levels[index - 1] ?? 0) + 1);
}

function getPathname(address: string) {
  return address && new URL(address).pathname;
}

function readStructuredData(root: HTMLElement): Thing[] {
  const script = root.querySelector('script[type="application/ld+json"]');
  return script ? JSON.parse(script.text)['@graph'] : [];
}

/**
 * Find references such as { "@id": "…#tags" } which the page doesn't describe.
 * Search engines read each page alone, so another page describing it is no help.
 */
function findUnresolvedIds(pageThings: readonly Thing[]) {
  const things = flattenThings(pageThings);
  const isReference = (thing: Thing) => Object.keys(thing).length === 1;
  const described = new Set(things.filter(thing => !isReference(thing)).map(thing => thing['@id']));
  return [
    ...new Set(things.filter(thing => isReference(thing) && !described.has(thing['@id'])).map(thing => thing['@id'])),
  ];
}

/** Each crumb in the data must lead to a page, as the visible ones do. */
function findBrokenBreadcrumbs() {
  return [...pages.values()].flatMap(({ path, things }) => {
    const trail = things.find(thing => thing['@type'] === 'BreadcrumbList');
    const items = (trail?.itemListElement ?? []) as { item: string }[];
    return items
      .map(({ item }) => URL.parse(item))
      .filter(url => url?.origin !== origin || !pages.has(url.pathname))
      .map(url => `${path} has a breadcrumb to ${url?.href}, which is not a page`);
  });
}

function flattenThings(value: unknown): Thing[] {
  if (Array.isArray(value)) return value.flatMap(flattenThings);
  if (typeof value !== 'object' || value === null) return [];
  const nested = Object.values(value).flatMap(flattenThings);
  return '@id' in value || '@type' in value ? [value as Thing, ...nested] : nested;
}

/** Links to this site, whether written as a path or as a full address. */
function readLinks(root: HTMLElement, path: string) {
  return root.querySelectorAll('a[href]').flatMap(link => {
    const url = new URL(link.getAttribute('href') ?? '', new URL(path, origin));
    return url.origin === origin ? [{ path: url.pathname, id: decodeURIComponent(url.hash.slice(1)) }] : [];
  });
}

function hasItems(list: unknown) {
  return typeof list === 'object' && list !== null && 'numberOfItems' in list && Number(list.numberOfItems) > 0;
}

/** A trail of one crumb leads nowhere. */
function hasMatchingBreadcrumb(root: HTMLElement, things: readonly Thing[]) {
  const visible = root.querySelectorAll('.breadcrumb li').map(item => item.text.trim());
  const trail = things.find(thing => thing['@type'] === 'BreadcrumbList');
  const items = (trail?.itemListElement ?? []) as { name: string }[];
  return visible.length !== 1 && visible.join('\n') === items.map(({ name }) => name).join('\n');
}

function findRepeated(values: readonly string[]) {
  return values.filter((value, index) => values.indexOf(value) !== index).join(', ');
}

function findBrokenLinks() {
  return [...pages.values()].flatMap(({ path, links }) =>
    links.flatMap(link => {
      const target = pages.get(link.path);
      // A link to a file, such as a Markdown copy, needs only the file.
      if (!target) return isServed(link.path) ? [] : [`${path} links to ${link.path}, which doesn't exist`];
      return link.id && !target.ids.includes(link.id)
        ? [`${path} links to ${link.path}#${link.id}, which doesn't exist`]
        : [];
    }),
  );
}

/** People need more than one way to reach a page (WCAG 2.4.5). */
function findPagesWithFewRoutes() {
  const sources = new Map<string, Set<string>>();
  for (const { path, links } of pages.values()) {
    for (const link of links) {
      if (link.path === path) continue;
      const linkingPages = sources.get(link.path) ?? new Set();
      sources.set(link.path, linkingPages.add(path));
    }
  }
  return [...pages.keys()].flatMap(path => {
    const count = sources.get(path)?.size ?? 0;
    return count < minimumRoutes ? [`${path} is linked from ${count} other pages`] : [];
  });
}

function findDuplicates(field: 'title' | 'description') {
  const canonicalPages = [...pages.values()].filter(page => page.canonicalPath === page.path);
  return [...Map.groupBy(canonicalPages, page => page[field])].flatMap(([value, members]) =>
    members.length > 1 ? [`${members.map(({ path }) => path).join(' and ')} share a ${field}: ${value}`] : [],
  );
}

function checkSitemap() {
  const xml = readBuildFile('sitemap-0.xml');
  const listed = new Set([...xml.matchAll(/<loc>([^<]*)<\/loc>/g)].map(([, url]) => new URL(url ?? '').pathname));
  return [...pages.values()].flatMap(({ path, canonicalPath }) => {
    if (!pages.has(canonicalPath)) return [`${path} has no valid canonical address`];
    const isCanonical = canonicalPath === path;
    return isCanonical === listed.has(path)
      ? []
      : [`${path} ${isCanonical ? 'is missing from' : 'should not be in'} the sitemap`];
  });
}

/** Check the files which agents read, where a dead link has no page to show. */
function findBrokenAgentLinks() {
  const files = [
    'llms.txt',
    '.well-known/ai-catalog.json',
    ...findFiles(file => /\.md$|llms-full\.txt$/.test(file)),
    'opensearch.xml',
  ];
  return files.flatMap(file => {
    const text = readBuildFile(file);
    return [...text.matchAll(/https?:\/\/[^\s)"'<>`]+/g)]
      .map(([address]) => URL.parse(address))
      .filter(url => url?.origin === origin)
      .map(url => url?.pathname ?? '')
      .filter(path => !isServed(path))
      .map(path => `/${file} links to ${path}, which doesn't exist`);
  });
}

/** The page for a missing address is kept out of search, and `/404/` redirects. */
function checkMissingPage() {
  const root = parse(readBuildFile('404.html'));
  return root.querySelector('link[rel="canonical"], meta[property="og:url"]')
    ? ['/404.html names an address of its own']
    : [];
}

/** Agents may look for the catalogue at either address, so both must agree. */
function findDifferentCatalogues() {
  const [first, second] = ['.well-known/ai-catalog.json', '.well-known/ard.json'];
  return readBuildFile(first) === readBuildFile(second) ? [] : [`/${first} and /${second} differ`];
}
