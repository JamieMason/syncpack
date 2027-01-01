import type { Code, Nodes, Parent, Root, RootContent } from 'mdast';
import type { VFile } from 'vfile';
import { readCodeMeta, writeCodeLabel } from './theme.ts';

export interface CodeBlock {
  code: string;
  lang?: string | null;
  /** The name of the file the code comes from. */
  title?: string;
  /** The heading and tab the code sits under, or the sentence which introduces it. */
  context?: string;
  /** Before the first heading, a page such as a question can be shown among others. */
  isBeforeHeadings?: boolean;
}

/**
 * Name each block of code for screen readers, as `nameCodeBlocks` does. A label
 * written after the fence is kept.
 */
export function labelCode() {
  return (tree: Root, file: VFile) => {
    const astro = file.data.astro as { frontmatter?: { title?: string } } | undefined;
    const found = findCodeBlocks(tree, astro?.frontmatter?.title).filter(({ node }) => !hasOwnLabel(node));
    const names = nameCodeBlocks(found.map(({ block }) => block));
    found.forEach(({ node }, index) => {
      node.meta = [node.meta, writeCodeLabel(names[index] ?? 'Example')].filter(Boolean).join(' ');
    });
  };
}

/**
 * Give each block on a page a short name which no other block there has: the
 * file's name, with its heading or tab when other blocks come from the same
 * file or it comes before the first heading; a command of one or two lines
 * itself; otherwise its heading. Only names which would still be shared get a
 * part number.
 */
function nameCodeBlocks(blocks: CodeBlock[]): string[] {
  const titles = countOf(blocks.map(({ title }) => title ?? ''));
  const names = blocks.map(block => {
    const needsContext = (titles.get(block.title ?? '') ?? 0) > 1 || block.isBeforeHeadings;
    return block.title && needsContext && block.context ? `${block.title}, ${block.context}` : nameCode(block);
  });
  const shared = countOf(names);
  const seen = new Map<string, number>();
  return names.map(name => {
    if ((shared.get(name) ?? 0) < 2) return name;
    const part = (seen.get(name) ?? 0) + 1;
    seen.set(name, part);
    return `${name}, part ${part}`;
  });
}

/** Name one block, with nothing else on the page to tell it apart from. */
export function nameCode({ code, lang, title, context }: CodeBlock): string {
  if (title) return title;
  const commands = code.split('\n').filter(line => line.trim() && !isComment(line));
  const [first] = commands;
  if (first && commands.length <= 2 && isShell(lang)) return first.trim();
  return context || sharedWords(commands) || 'Example';
}

/** Each block of code in document order, with what surrounds it. */
function findCodeBlocks(tree: Root, pageTitle: string | undefined) {
  const found: { node: Code; block: CodeBlock }[] = [];
  let heading = pageTitle;
  let isBeforeHeadings = true;
  const walk = (parent: Parent, tab: string | undefined) => {
    parent.children.forEach((node, index) => {
      if (node.type === 'heading') {
        heading = textOf(node) || heading;
        isBeforeHeadings = false;
      } else if (node.type === 'code') {
        const context = [heading, tab].filter(Boolean).join(', ') || introductionTo(parent.children, index);
        const { title } = readCodeMeta(node.meta ?? '');
        found.push({ node, block: { code: node.value, lang: node.lang, title, context, isBeforeHeadings } });
      } else if ('children' in node) {
        walk(node, tabLabelOf(node) ?? tab);
      }
    });
  };
  walk(tree, undefined);
  return found;
}

/** A sentence such as "Each line looks like this:" introduces the block after it. */
function introductionTo(siblings: RootContent[], index: number) {
  const previous = siblings[index - 1];
  const text = previous?.type === 'paragraph' ? textOf(previous) : '';
  return text.endsWith(':') ? text.slice(0, -1).trim() : undefined;
}

/** MDX adds this kind of node, which plain Markdown types don't know. */
interface JsxElement {
  type: string;
  name?: string | null;
  attributes?: { name?: string; value?: unknown }[];
}

/** `<TabItem label="Long form">` names the code inside it. */
function tabLabelOf(node: JsxElement) {
  if (node.type !== 'mdxJsxFlowElement' || node.name !== 'TabItem') return undefined;
  const label = node.attributes?.find(attribute => attribute.name === 'label')?.value;
  return typeof label === 'string' ? label : undefined;
}

const textOf = (node: Nodes): string => wordsOf(node).trim();

/** The words of a node and everything in it. An expression's code isn't words. */
const wordsOf = (node: Nodes): string =>
  (node.type === 'text' || node.type === 'inlineCode' ? node.value : '') +
  ('children' in node ? node.children.map(child => wordsOf(child as Nodes)).join('') : '');

/** The words every command starts with, such as `syncpack fix --reporter`. */
function sharedWords(commands: string[]) {
  if (commands.length < 2) return '';
  const [first = [], ...others] = commands.map(command => command.trim().split(/\s+/));
  const count = first.findIndex((word, index) => others.some(words => words[index] !== word));
  return first.slice(0, count < 0 ? first.length : count).join(' ');
}

const hasOwnLabel = (node: Code) => {
  const { label, title } = readCodeMeta(node.meta ?? '');
  return label !== title;
};

const isComment = (line: string) => /^\s*(#|\/\/)/.test(line);

const isShell = (lang: string | null | undefined) => !lang || ['bash', 'sh', 'shell'].includes(lang);

function countOf(values: string[]) {
  return values.reduce((counts, value) => counts.set(value, (counts.get(value) ?? 0) + 1), new Map<string, number>());
}
