import type { DocPage } from '../docs.ts';
import { type MenuLink, getMenu } from '../menus/menu.ts';
import { paths } from '../paths.ts';
import { type SectionKey, sections } from '../sections.ts';

export interface Crumb {
  name: string;
  path: string;
}

/**
 * Lead down to a page through the links the menu nests it under. The visible
 * breadcrumb and its structured data both come from here, so they agree. A
 * page the menu nests under nothing needs no trail.
 */
export function getTrail(page: DocPage | undefined): Crumb[] {
  if (!page) return [];
  const above = findAncestors(page, [page.path]);
  return above.length > 0 ? [...above, { name: page.title, path: page.path }] : [];
}

function findAncestors(page: DocPage, seen: readonly string[]): Crumb[] {
  const parent = findParent(page);
  if (!parent || seen.includes(parent.path)) return [];
  const sectionPage = toSectionPage(parent.path);
  const above = sectionPage ? findAncestors(sectionPage, [...seen, parent.path]) : [];
  return [...above, { name: parent.label, path: parent.path }];
}

/** The link which the menu shows a page under, other than the way back to every page. */
function findParent(page: DocPage): MenuLink | undefined {
  // Where the menu puts a page depends on the page alone, not on the others.
  const menu = getMenu(page.path, [page]);
  if (menu.heading) {
    const parent = menu.heading.path === page.path ? menu.up : menu.heading;
    return parent?.path === paths.home ? undefined : parent;
  }
  const { heading } = menu.sections.find(({ links }) => links.some(({ path }) => path === page.path)) ?? {};
  return typeof heading === 'object' && heading.path !== page.path ? heading : undefined;
}

/** A section's own page, as the menu needs it to say where the section sits. */
function toSectionPage(path: string): DocPage | undefined {
  const key = (Object.keys(sections) as SectionKey[]).find(candidate => sections[candidate].path === path);
  if (!key) return undefined;
  const { label } = sections[key];
  return {
    path,
    title: label,
    description: label,
    section: key,
    isIndex: true,
    order: 0,
    status: undefined,
    topic: undefined,
    badge: undefined,
    sources: [],
  };
}
