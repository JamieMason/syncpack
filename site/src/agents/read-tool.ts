import { paths } from '../paths.ts';
import { fetchPage, type Library, locatePage } from './library.ts';
import { readMarkdown } from './markdown-section.ts';
import { readText, type Tool } from './tool.ts';

const pagesPerCall = 10;

export function createReadTool(
  library: Library,
  /** The page which the person has open. */
  location: Pick<Location, 'pathname' | 'search'>,
): Tool {
  return {
    name: 'read_page',
    title: 'Read documentation pages',
    description:
      'Reads whole pages of the syncpack documentation as Markdown: a command and its options, a configuration property, a kind of version group, what a status code means and how to fix it, or a guide. Give several pages to read them together. With none, it reads the page the person has open.',
    inputSchema: {
      type: 'object',
      properties: {
        pages: {
          type: 'array',
          items: { type: 'string' },
          maxItems: pagesPerCall,
          description: 'Paths from search_docs, links, or names such as "DiffersToPin", "fix" or "sortAz".',
        },
        section: {
          type: 'string',
          description:
            'A heading on the page, such as "Options" or "--dry-run", to read only the part under it. Not a site section.',
        },
      },
    },
    annotations: { readOnlyHint: true },
    async execute(input, options) {
      const section = readText(input.section);
      const signal = options?.signal ?? null;
      const given = readReferences(input.pages);
      if (given.length === 0) return readOpenPage(library, location, section, signal);
      const located = await Promise.all(
        given.map(async reference => ({ reference, page: await locatePage(library, reference) })),
      );
      // "fix", "/command/fix/" and a link to it are one page, read once.
      const found = located.map(({ page }) => ('path' in page ? page.path : undefined));
      const unique = located.filter((_, index) => found[index] === undefined || found.indexOf(found[index]) === index);
      const read = async ({ reference, page }: (typeof unique)[number]) => {
        const loaded = 'problem' in page ? page : await fetchPage(library, reference, page, signal);
        return 'problem' in loaded ? loaded.problem : readMarkdown(loaded.markdown, section);
      };
      const [only] = unique;
      if (only && unique.length === 1) return read(only);
      const texts = await Promise.all(
        unique.slice(0, pagesPerCall).map(async item => `Page: ${item.reference}\n\n${await read(item)}`),
      );
      const left = unique.slice(pagesPerCall).map(({ reference }) => reference);
      if (left.length > 0) texts.push(`Not read yet, so call again: ${left.join(', ')}`);
      return texts.join('\n\n---\n\n');
    },
  };
}

/** Accept one page as well as a list, and read each page once. */
const readReferences = (input: unknown) => [
  ...new Set((Array.isArray(input) ? input : [input]).map(readText).filter(Boolean)),
];

/** The search page and the page for a missing address have nothing to read. */
async function readOpenPage(
  library: Library,
  { pathname, search }: Pick<Location, 'pathname' | 'search'>,
  section: string,
  signal: AbortSignal | null,
) {
  if (pathname === paths.search) {
    const query = new URLSearchParams(search).get('q')?.trim();
    return query
      ? `The open page shows search results for "${query}". Call search_docs with that query to get them.`
      : 'The open page is the search page, with nothing searched for yet. Call search_docs with a query.';
  }
  const page = await locatePage(library, pathname);
  const loaded = 'problem' in page ? page : await fetchPage(library, pathname, page, signal);
  if ('problem' in loaded)
    return loaded.missing
      ? `The open page, ${pathname}, is not a page of the documentation. Call search_docs to find one.`
      : loaded.problem;
  return readMarkdown(loaded.markdown, section);
}
