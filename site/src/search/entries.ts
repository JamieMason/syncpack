import { getDocPages } from '../docs.ts';
import { paths } from '../paths.ts';
import { sections } from '../sections.ts';
import { stripMarkdown } from '../text.ts';
import type { SearchEntry } from './search.ts';

/** Every page but the search page itself, as the search index lists it. */
export async function getSearchEntries(): Promise<SearchEntry[]> {
  const pages = await getDocPages();
  return pages
    .filter(page => page.path !== paths.search)
    .map(page => ({
      title: page.title,
      path: page.path,
      summary: stripMarkdown(page.description),
      section: page.section ? sections[page.section].label : '',
    }));
}
