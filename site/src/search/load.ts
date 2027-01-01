import { paths } from '../paths.ts';
import type { SearchEntry } from './search.ts';

let loading: Promise<SearchEntry[]> | undefined;

/** Fetch the index on the first search. A failed fetch can be tried again. */
export function loadEntries(): Promise<SearchEntry[]> {
  loading ??= fetchEntries().catch((error: unknown) => {
    loading = undefined;
    throw error;
  });
  return loading;
}

async function fetchEntries(): Promise<SearchEntry[]> {
  const response = await fetch(paths.searchIndex);
  if (!response.ok) throw new Error(`The search index gave status ${response.status}`);
  return response.json();
}
