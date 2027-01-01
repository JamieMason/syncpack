import { type DocPage, getDocPages } from '../docs.ts';

/** The page at this address, which every page but the 404 page has. */
export async function requireDocPage(pathname: string): Promise<DocPage> {
  const page = (await getDocPages()).find(({ path }) => path === pathname);
  if (!page) throw new Error(`No page is listed at ${pathname}`);
  return page;
}

/** The pages a section's own page lists. */
export async function getMembers(index: DocPage): Promise<DocPage[]> {
  if (!index.isIndex) return [];
  return (await getDocPages()).filter(page => page.section === index.section && !page.isIndex);
}
