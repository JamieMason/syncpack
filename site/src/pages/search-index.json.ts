import { getSearchEntries } from '../search/entries.ts';

export const GET = async () => Response.json(await getSearchEntries());
