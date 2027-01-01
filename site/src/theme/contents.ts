import type { MarkdownHeading } from 'astro';

export interface Section extends MarkdownHeading {
  children: MarkdownHeading[];
}

/**
 * List the sections of a page, each with the headings below it, such as the
 * options of a command. A single link is no list, so it gets none.
 */
export function getContents(given: MarkdownHeading[]): Section[] {
  // A heading followed by a badge ends in the space before it.
  const headings = given.map(heading => ({ ...heading, text: heading.text.trim() }));
  const sections = headings.flatMap((heading, index) => {
    if (heading.depth !== 2) return [];
    const next = headings.findIndex((later, at) => at > index && later.depth <= 2);
    const below = headings.slice(index + 1, next < 0 ? undefined : next);
    return [{ ...heading, children: below.filter(({ depth }) => depth === 3) }];
  });
  const links = sections.reduce((count, { children }) => count + 1 + children.length, 0);
  return links > 1 ? sections : [];
}
