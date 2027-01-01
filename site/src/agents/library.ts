import { getMarkdownPath } from '../paths.ts';
import type { SearchEntry } from '../search/search.ts';
import { findPage, isName } from './find-page.ts';

/** Where the tools find the documentation. The browser gives it. */
export interface Library {
  origin: string;
  fetch(path: string, options: { signal: AbortSignal | null }): Promise<Response>;
  loadEntries(): Promise<SearchEntry[]>;
}

/** What to do instead, written for the agent. `missing` when no page has that path. */
type Problem = { problem: string; missing?: boolean };
type PageAddress = { path: string; hash: string };

export type LoadedPage = (PageAddress & { markdown: string }) | Problem;

const noPage = (reference: string): Problem => ({
  problem: `No page at "${reference}". Call search_docs to find its path.`,
  missing: true,
});

/** Find the page a reference names. Only a name needs the search index. */
export async function locatePage(library: Library, reference: string): Promise<PageAddress | Problem> {
  const entries = isName(reference) ? await library.loadEntries().catch(() => undefined) : [];
  if (!entries)
    return {
      problem: `The search index could not be loaded, so "${reference}" can't be looked up by name. Give its path, such as /command/fix/, or try again in a moment.`,
    };
  const found = findPage(reference, entries, library.origin);
  if (found.kind === 'other-site')
    return {
      problem: `"${reference}" is on another site. Use a path from search_docs.`,
    };
  if (found.kind === 'choice')
    return {
      problem: `"${reference}" could be ${found.entries.map(({ title, path }) => `${title} (${path})`).join(', ')}. Use one of those paths.`,
    };
  if (found.kind === 'missing') return noPage(reference);
  return { path: found.path, hash: found.hash };
}

/** Load the Markdown copy of a page which has been located. */
export async function fetchPage(
  library: Library,
  reference: string,
  { path, hash }: PageAddress,
  signal: AbortSignal | null = null,
): Promise<LoadedPage> {
  try {
    const response = await library.fetch(getMarkdownPath(path), { signal });
    if (response.status === 404) return noPage(reference);
    if (!response.ok) return { problem: 'The page could not be loaded. Try again in a moment.' };
    return { path, hash, markdown: await response.text() };
  } catch {
    if (signal?.aborted) return { problem: 'Cancelled.' };
    return { problem: 'The page could not be loaded. Check the connection and try again.' };
  }
}

/** Load the Markdown copy of a page, or say why it can't be read. */
export async function loadPage(
  library: Library,
  reference: string,
  signal: AbortSignal | null = null,
): Promise<LoadedPage> {
  const located = await locatePage(library, reference);
  return 'problem' in located ? located : fetchPage(library, reference, located, signal);
}
