interface Heading {
  level: number;
  title: string;
  line: number;
}

const headingLine = /^(#{1,6}) (.*)$/;
const fenceOpening = /^ {0,3}(`{3,}|~{3,})/;
const fenceClosing = /^ {0,3}(`{3,}|~{3,})\s*$/;
// An option such as `--dry-run` sits under "Options", one level down.
const readableLevels = new Set([2, 3]);

const normalise = (title: string) => title.replaceAll('`', '').replace(/\s+/g, ' ').trim().toLowerCase();
const display = (heading: Heading) => heading.title.replaceAll('`', '').trim();

/** Read a page from top to bottom, or only the section with one heading. */
export function readMarkdown(markdown: string, wanted?: string) {
  if (!wanted) return markdown.trim();
  const lines = markdown.split('\n');
  const headings = findHeadings(lines);
  const sections = headings.filter(({ level }) => readableLevels.has(level));
  const found = sections.find(({ title }) => normalise(title) === normalise(wanted));
  if (found) {
    const next = headings.find(({ level, line }) => line > found.line && level <= found.level);
    return lines.slice(found.line, next?.line).join('\n').trim();
  }
  return sections.length > 0
    ? `This page has no "${wanted}" section. Its sections are: ${listSections(sections)}.`
    : `This page has no sections. Leave "section" out to read all of it.`;
}

/** Headings outside code blocks, where `## ` can be a line of a script. */
function findHeadings(lines: readonly string[]) {
  let fence = '';
  return lines.flatMap((text, line): Heading[] => {
    if (fence) {
      const [, closing = ''] = fenceClosing.exec(text) ?? [];
      if (closing.startsWith(fence[0] ?? '') && closing.length >= fence.length) fence = '';
      return [];
    }
    const [, opening] = fenceOpening.exec(text) ?? [];
    if (opening) {
      fence = opening;
      return [];
    }
    const [, hashes, title] = headingLine.exec(text) ?? [];
    return hashes && title ? [{ level: hashes.length, title, line }] : [];
  });
}

/** Each option follows its own heading, as in "Options (--dry-run, --no-ansi)". */
function listSections(sections: readonly Heading[]) {
  const top = Math.min(...sections.map(({ level }) => level));
  const groups: { heading: Heading; children: Heading[] }[] = [];
  for (const heading of sections) {
    const parent = groups.at(-1);
    if (heading.level > top && parent) parent.children.push(heading);
    else groups.push({ heading, children: [] });
  }
  return groups
    .map(({ heading, children }) =>
      children.length > 0 ? `${display(heading)} (${children.map(display).join(', ')})` : display(heading),
    )
    .join(', ');
}
