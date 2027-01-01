import { indexPages } from '../page/index-pages.ts';
import { getMarkdownPath, paths } from '../paths.ts';
import { type SectionKey, sections } from '../sections.ts';
import { stripMarkdown } from '../text.ts';

/** Give a file's links full addresses, as an agent reads it away from the site. */
export const resolveLinks = (markdown: string, origin: URL) =>
  markdown.replace(/\]\((\/[^)]*)\)/g, (_, path: string) => `](${new URL(path, origin).href})`);

interface ListedPage {
  path: string;
  title: string;
  description: string;
  section: SectionKey | undefined;
}

/** Start with what to remember, then list every page by its Markdown copy. */
export function writeLlmsText(intro: string, pages: readonly ListedPage[], skillPath: string, origin: URL) {
  const toUrl = (path: string) => new URL(path, origin).href;
  const toCopy = (path: string) => toUrl(getMarkdownPath(path));
  const lists = Object.entries(sections).flatMap(([key, { label }]) => {
    const members = pages.filter(page => page.section === key);
    if (members.length === 0) return [];
    const lines = members.map(page => `- [${page.title}](${toCopy(page.path)}): ${stripMarkdown(page.description)}`);
    return [`## ${label}\n\n${lines.join('\n')}\n`];
  });
  return `${resolveLinks(intro, origin).trim()}

## Read these docs

Every page has a Markdown copy. Replace the last \`/\` of its address with \`.md\`.

- [Use syncpack with AI agents](${toCopy(indexPages.agents.path)}): add the skill, or give an agent these docs
- [Skill](${toUrl(skillPath)}): how to configure and run syncpack, for a coding agent to load when it needs it
- [Complete docs](${toUrl(paths.llmsFull)}): every page of a section in one file
- [Search](${toCopy(paths.search)}): every page, by section

${lists.join('\n')}`;
}
