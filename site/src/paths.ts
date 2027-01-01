/** Every address the theme builds itself is built here. */
export const paths = {
  home: '/',
  search: '/search/',
  agents: '/agents/',
  status: '/status/',
  faq: '/faq/',
  openSearch: '/opensearch.xml',
  searchIndex: '/search-index.json',
  llms: '/llms.txt',
  llmsFull: '/llms-full.txt',
  /** Every page of a section, in one file. */
  fullText: (pathname: string) => `${pathname}llms-full.txt`,
} as const;

const indexPage = /\/?index\.html$/;

/** `/command/fix/` becomes `command/fix`, and the home page is empty. */
export const toSlug = (pathname: string) => pathname.replace(/^\/+|\/+$/g, '').replace(indexPage, '');

/** `/command/fix/` has a Markdown copy at `/command/fix.md`. */
export const getMarkdownPath = (pathname: string) => `/${toSlug(pathname) || 'index'}.md`;

/** `/command/fix.md` is the copy of `/command/fix/`. */
export const getPagePath = (markdownPath: string) => {
  const slug = toSlug(markdownPath.replace(/\.md$/, ''));
  return slug === 'index' ? '/' : `/${slug}/`;
};
