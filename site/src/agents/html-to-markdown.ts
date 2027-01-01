import type { Element, ElementContent, Root, RootContent } from 'hast';
import type { Code, Root as MdastRoot } from 'mdast';
import rehypeParse from 'rehype-parse';
import rehypeRemark from 'rehype-remark';
import remarkGfm from 'remark-gfm';
import remarkStringify from 'remark-stringify';
import { unified } from 'unified';
import { getMarkdownPath } from '../paths.ts';

export interface PageText {
  title: string;
  description: string;
  markdown: string;
}

/** Parts of a page which only make sense with the page around them. */
const isLeftOut = (element: Element) =>
  ['script', 'style', 'form', 'wbr', 'meta', 'h1'].includes(element.tagName) ||
  hasClass(element, 'page-bar') ||
  hasClass(element, 'lead') ||
  hasClass(element, 'updated') ||
  element.properties.id === 'search-status' ||
  element.properties.id === 'search-results';

/**
 * Write the content of a page's `<main>` as Markdown. Links to other pages
 * lead to their Markdown copies, so an agent can follow them.
 */
export function htmlToMarkdown(html: string, page: URL): PageText {
  const tree = unified().use(rehypeParse, { fragment: true }).parse(html);
  const title = textOf(find(tree, element => element.tagName === 'h1'));
  const lead = find(tree, element => hasClass(element, 'lead'));
  const description = lead ? toMarkdown(simplify(element('p', lead.children), page)) : '';
  const markdown = toMarkdown(simplify(tree, page));
  return { title, description, markdown };
}

function toMarkdown(tree: Root | Element) {
  const mdast = unified()
    .use(rehypeRemark, { handlers: { pre: codeBlock } })
    .runSync(tree.type === 'root' ? tree : { type: 'root', children: [tree] });
  return unified()
    .use(remarkGfm)
    .use(remarkStringify, { bullet: '-', rule: '-', fences: true })
    .stringify(mdast as MdastRoot)
    .trim();
}

function hasClass(element: Element, name: string) {
  const classes = element.properties.className;
  return Array.isArray(classes) && classes.includes(name);
}

function find(node: Root | Element, matches: (element: Element) => boolean): Element | undefined {
  for (const child of node.children) {
    if (child.type !== 'element') continue;
    if (matches(child)) return child;
    const found = find(child, matches);
    if (found) return found;
  }
  return undefined;
}

function textOf(node: Root | RootContent | undefined): string {
  if (!node) return '';
  if (node.type === 'text') return node.value;
  if (node.type !== 'element' && node.type !== 'root') return '';
  return node.children.map(child => textOf(child)).join('');
}

const element = (tagName: string, children: ElementContent[], properties: Element['properties'] = {}): Element => ({
  type: 'element',
  tagName,
  properties,
  children,
});

const text = (value: string): ElementContent => ({ type: 'text', value });

/** Turn the theme's own parts into the plain HTML which Markdown can say. */
function simplify<T extends Root | Element>(node: T, page: URL): T {
  const children = node.children.flatMap((child): RootContent[] => {
    if (child.type !== 'element') return [child];
    if (isLeftOut(child)) return [];
    const inner = simplify(child, page);
    return [rewrite(inner, page)];
  });
  return { ...node, children } as T;
}

function rewrite(node: Element, page: URL): Element {
  if (node.tagName === 'a') return rewriteLink(node, page);
  if (/^h[2-6]$/.test(node.tagName)) return moveBadges(node);
  // A note to the reader becomes a quote, led by its title.
  if (hasClass(node, 'note') || hasClass(node, 'starlight-aside')) {
    const [heading, ...rest] = node.children.filter(child => child.type === 'element');
    const title = textOf(heading).trim();
    return element('blockquote', [element('p', [element('strong', [text(title)])]), ...rest]);
  }
  // Each way of writing something is led by its name.
  if (node.tagName === 'figure' && hasClass(node, 'variant')) {
    const [caption, ...rest] = node.children.filter(child => child.type === 'element');
    return element('div', [element('p', [element('strong', [text(textOf(caption).trim())])]), ...rest]);
  }
  if (node.tagName === 'details') {
    const [summary, ...rest] = node.children.filter(child => child.type === 'element');
    return element('div', [element('p', [element('strong', [text(textOf(summary).trim())])]), ...rest]);
  }
  // A list of pages with their descriptions.
  if (node.tagName === 'dl') {
    const rows = node.children.filter(child => child.type === 'element');
    return element(
      'ul',
      rows.map(row => {
        const [term, detail] = row.children.filter(child => child.type === 'element');
        return element('li', [...(term?.children ?? []), ...(detail ? [text(': '), ...detail.children] : [])]);
      }),
    );
  }
  // A file's name becomes the title of its code block.
  if (node.tagName === 'figure' && hasClass(node, 'code')) {
    const [caption, pre] = node.children.filter(child => child.type === 'element');
    if (pre) pre.properties = { ...pre.properties, dataTitle: textOf(caption).trim() };
    return element('div', pre ? [pre] : []);
  }
  return node;
}

/**
 * A heading's id is made from its words without its badges, so a Markdown
 * renderer only gives it the same id when the badges follow on their own line.
 */
function moveBadges(node: Element): Element {
  const isBadge = (child: ElementContent) => child.type === 'element' && hasClass(child, 'badge');
  const badges = node.children.filter(isBadge);
  if (badges.length === 0) return node;
  const heading = { ...node, children: node.children.filter(child => !isBadge(child)) };
  const words = badges.flatMap((badge, index) => [
    ...(index > 0 ? [text(' ')] : []),
    badge.type === 'element' && badge.tagName === 'code' ? badge : text(`(${textOf(badge)})`),
  ]);
  return element('div', [heading, element('p', words)]);
}

/** A link within the page also leads to its copy, as a section's full text joins many pages. */
function rewriteLink(node: Element, page: URL): Element {
  const href = String(node.properties.href ?? '');
  if (!(href.startsWith('/') || href.startsWith('#'))) return node;
  const url = new URL(href, page);
  const isCopied = url.pathname.endsWith('/');
  const target = isCopied ? new URL(`${getMarkdownPath(url.pathname)}${url.hash}`, page) : url;
  return { ...node, properties: { ...node.properties, href: target.href } };
}

/** Keep each block's language, and the name of the file it shows. */
function codeBlock(_: unknown, node: Element): Code {
  const language = node.properties.dataLanguage;
  const title = node.properties.dataTitle;
  return {
    type: 'code',
    lang: typeof language === 'string' && language !== 'plaintext' ? language : null,
    meta: typeof title === 'string' && title ? `title=${JSON.stringify(title)}` : null,
    value: textOf(node).replace(/\n$/, ''),
  };
}
