import { type SearchEntry, search } from '../search/search.ts';
import { sections } from '../sections.ts';
import { splitFirstSentence } from '../sentence.ts';
import { readText } from './tool.ts';

const resultsPerPage = 8;
// A list of names is short enough to show more of it at once.
const namesPerPage = 20;
const echoLength = 60;
const wordsShown = 5;
// The search splits a query into words of letters and numbers.
const wordCharacter = /[\p{L}\p{N}]/u;

/** The sections a search can be kept to, by the names the menus use. */
export const sectionNames: string[] = Object.values(sections).map(({ label }) => label);

export interface SearchAnswer {
  total: number;
  results: {
    title: string;
    path: string;
    section?: string;
    summary?: string;
  }[];
  next_page?: number;
  /** What to do next, when the results alone don't make that clear. */
  advice?: string;
}

const advise = (advice: string): SearchAnswer => ({
  total: 0,
  results: [],
  advice,
});

export async function searchDocs(
  input: Record<string, unknown>,
  loadEntries: () => Promise<SearchEntry[]>,
): Promise<SearchAnswer> {
  const query = readText(input.query);
  const section = readSection(input.section);
  if (section === false)
    return advise(`Not a section: ${echo(input.section)}. Use one of ${sectionNames.join(', ')}, or leave it out.`);
  if (!query && !section) return advise('Pass a query, a section or both.');
  const page = readPageNumber(input.page_number);
  if (page === false) return advise('page_number is a whole number from 1, such as next_page from the last answer.');

  const entries = await loadEntries().catch(() => undefined);
  if (!entries) return advise('The search index could not be loaded. Try again in a moment.');
  const found = search(entries, { query, section });
  const total = found.entries.length;
  if (total === 0) return advise(explainNothing(entries, query, section));

  // Without words the search lists names, as it does for a section alone.
  const hasWords = wordCharacter.test(query);
  const perPage = hasWords ? resultsPerPage : namesPerPage;
  const pages = Math.ceil(total / perPage);
  if (page > pages) return { total, results: [], advice: `The last page is ${pages}.` };
  const start = (page - 1) * perPage;
  return {
    total,
    results: found.entries.slice(start, start + perPage).map(entry => describeEntry(entry, hasWords)),
    ...(page < pages && { next_page: page + 1 }),
    ...(found.missedWords.length > 0 && {
      advice: `No result mentions ${listWords(found.missedWords)}. These are the closest.`,
    }),
  };
}

/** A section by its name, `undefined` for none, or `false` for an unknown one. */
function readSection(value: unknown): string | undefined | false {
  if (value === undefined || value === null) return undefined;
  if (typeof value !== 'string') return false;
  const text = value.trim();
  if (!text) return undefined;
  return sectionNames.find(name => name.toLowerCase() === text.toLowerCase()) ?? false;
}

function describeEntry({ title, path, section, summary }: SearchEntry, hasSummary: boolean) {
  return {
    title,
    path,
    ...(section && { section }),
    ...(hasSummary && { summary: splitFirstSentence(summary)[0] }),
  };
}

/** Say whether the section was the problem, or the words were. */
function explainNothing(entries: readonly SearchEntry[], query: string, section: string | undefined) {
  if (section && query) {
    const elsewhere = search(entries, { query }).entries.length;
    if (elsewhere > 0) return `Nothing in ${section} matches. Without the section there are ${elsewhere}.`;
  }
  return `Nothing matches "${echo(query)}". Try another word for it, such as the name of a command, a property of .syncpackrc or a status code.`;
}

/** The page to show, or `false` for one which can't be a page. */
function readPageNumber(value: unknown): number | false {
  if (value === undefined || value === null) return 1;
  const page = typeof value === 'string' && value.trim() ? Number(value) : value;
  return typeof page === 'number' && Number.isInteger(page) && page >= 1 ? page : false;
}

/** Repeat what the agent gave, short enough to read. */
function echo(value: unknown) {
  const text = typeof value === 'string' ? value : (JSON.stringify(value) ?? String(value));
  return text.length > echoLength ? `${text.slice(0, echoLength)}...` : text;
}

function listWords(words: readonly string[]) {
  const unique = [...new Set(words)];
  const shown = unique.slice(0, wordsShown).map(echo).join(', ');
  return unique.length > wordsShown ? `${shown} and ${unique.length - wordsShown} more` : shown;
}
