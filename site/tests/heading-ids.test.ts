import assert from 'node:assert/strict';
import { test } from 'node:test';
import { rehypeHeadingIds } from '@astrojs/markdown-remark';
import type { Element, ElementContent, Root } from 'hast';
import { VFile } from 'vfile';
import { headingIds } from '../src/markdown/heading-ids.ts';

const badge = () =>
  ({ type: 'mdxJsxTextElement', name: 'Badge', attributes: [], children: [] }) as never as ElementContent;

const text = (value: string): ElementContent => ({ type: 'text', value });

const heading = (...children: ElementContent[]): Element => ({
  type: 'element',
  tagName: 'h3',
  properties: {},
  children,
});

const astroIds = rehypeHeadingIds() as (tree: Root, file: VFile) => void;

/** Run this plugin, then Astro's own, as a page of MDX does. */
const run = (...headings: Element[]) => {
  const tree: Root = { type: 'root', children: headings };
  const file = new VFile({ path: 'page.mdx' });
  headingIds()(tree, file);
  astroIds(tree, file);
  return headings.map(({ properties, children }) => ({
    id: properties.id,
    text: children.map(child => ('value' in child ? child.value : '')).join(''),
  }));
};

test('a heading which ends in a component gets the id of its words alone', () => {
  assert.equal(run(heading(text('dependencies '), badge()))[0]?.id, 'dependencies');
});

test('a heading which ends in a component keeps the space people read', () => {
  assert.equal(run(heading(text('--reporter '), badge()))[0]?.text, '--reporter ');
});

test('a heading with no component gets the id Astro gives it', () => {
  assert.deepEqual(run(heading(text('How groups are assigned'))), [
    { id: 'how-groups-are-assigned', text: 'How groups are assigned' },
  ]);
});

test('headings with the same words still get distinct ids', () => {
  const ids = run(heading(text('strategy '), badge()), heading(text('strategy')), heading(text('strategy '), badge()));
  assert.deepEqual(
    ids.map(({ id }) => id),
    ['strategy', 'strategy-1', 'strategy-2'],
  );
});

test('text after the component keeps its spaces', () => {
  const [result] = run(heading(text('dependencies '), badge(), text(' later')));
  assert.equal(result?.text, 'dependencies  later');
});
