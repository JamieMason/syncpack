import type { DocPage } from '../docs.ts';

/**
 * Name the field a page needs to appear in the lists of its section. Without
 * it, a status page or question would drop out of every list of them.
 */
export function findMissingGrouping(page: Pick<DocPage, 'section' | 'isIndex' | 'status' | 'topic'>) {
  if (page.isIndex) return undefined;
  if (page.section === 'status' && !page.status) return 'status';
  if (page.section === 'faq' && !page.topic) return 'topic';
  return undefined;
}
