import { rehypeHeadingIds } from '@astrojs/markdown-remark';
import type { Root, Text } from 'hast';
import { visit } from 'unist-util-visit';
import type { VFile } from 'vfile';

/**
 * A heading such as `### dependencies <Badge text="Optional" />` would get the
 * id `dependencies-`, from the space before the badge, so links to
 * `#dependencies` would miss. Give each heading the id Astro would give its
 * text without that space, then put the space back for people to read. Astro
 * keeps an id which is already set.
 */
export const headingIds = () => (tree: Root, file: VFile) => {
  const trimmed = spacesBeforeComponents(tree);
  trimmed.forEach(({ node, value }) => {
    node.value = value.trimEnd();
  });
  assignIds(tree, file);
  trimmed.forEach(({ node, value }) => {
    node.value = value;
  });
};

/** Astro's own plugin, which finishes before it returns. */
const assignIds = rehypeHeadingIds() as (tree: Root, file: VFile) => void;

/** Text in a heading which comes just before a component, as it was written. */
function spacesBeforeComponents(tree: Root) {
  const found: { node: Text; value: string }[] = [];
  visit(tree, 'element', element => {
    if (!isHeading(element.tagName)) return;
    element.children.forEach((child, index) => {
      const next = element.children[index + 1];
      if (child.type === 'text' && next && isComponent(next)) found.push({ node: child, value: child.value });
    });
  });
  return found;
}

const isHeading = (tagName: string) => /^h[1-6]$/.test(tagName);

/** MDX adds this kind of node, which plain HTML types don't know. */
const isComponent = (node: { type: string }) => node.type === 'mdxJsxTextElement';
