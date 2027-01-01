import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Code, Heading, Paragraph, Root, RootContent } from 'mdast';
import { VFile } from 'vfile';
import { labelCode, nameCode } from '../src/code/label-code.ts';
import { readCodeMeta } from '../src/code/theme.ts';

const heading = (value: string): Heading => ({ type: 'heading', depth: 2, children: [{ type: 'text', value }] });

const paragraph = (value: string): Paragraph => ({ type: 'paragraph', children: [{ type: 'text', value }] });

const code = (value: string, lang = 'bash', meta?: string): Code => ({ type: 'code', lang, meta, value });

const json = (title?: string) => code('{\n  "source": ["apps/*"]\n}', 'json', title ? `title="${title}"` : undefined);

const tab = (label: string, ...children: RootContent[]) =>
  ({
    type: 'mdxJsxFlowElement',
    name: 'TabItem',
    attributes: [{ type: 'mdxJsxAttribute', name: 'label', value: label }],
    children,
  }) as never as RootContent;

/** The name each block of a page is given, in order, as the highlighter reads it. */
const labelsOf = (children: RootContent[], title?: string) => {
  const tree: Root = { type: 'root', children };
  const file = new VFile({ data: { astro: { frontmatter: { title } } } });
  labelCode()(tree, file);
  const labels: string[] = [];
  const collect = (node: RootContent | Root) => {
    if (node.type === 'code') labels.push(readCodeMeta(node.meta ?? '').label ?? '');
    if ('children' in node) for (const child of node.children) collect(child as RootContent);
  };
  collect(tree);
  return labels;
};

test('a short command is named by the command', () => {
  assert.deepEqual(labelsOf([heading('Introduction'), json(), code('syncpack update --dependencies react')]), [
    'Introduction',
    'syncpack update --dependencies react',
  ]);
});

test('a short command is named by its first line which is not a comment', () => {
  assert.deepEqual(labelsOf([heading('Usage'), code('# Check only\nsyncpack lint')]), ['syncpack lint']);
});

test('longer code is named by its heading', () => {
  assert.deepEqual(labelsOf([heading('Examples'), code('syncpack lint\nsyncpack fix\nsyncpack format')]), ['Examples']);
});

test('a block with no heading is named by the sentence which introduces it', () => {
  assert.deepEqual(labelsOf([paragraph('Each line has the type JsonOutput:'), json()]), [
    'Each line has the type JsonOutput',
  ]);
});

test('a file is named by its title when no other block shares it', () => {
  assert.deepEqual(labelsOf([heading('Examples'), json('.syncpackrc.json')]), ['.syncpackrc.json']);
});

test('files with the same title are told apart by their headings', () => {
  assert.deepEqual(
    labelsOf([heading('Default value'), json('.syncpackrc.json'), heading('Disable'), json('.syncpackrc.json')]),
    ['.syncpackrc.json, Default value', '.syncpackrc.json, Disable'],
  );
});

test('a file before any heading is named with the page, which may be shown among others', () => {
  assert.deepEqual(labelsOf([json('.syncpackrc.json')], 'How do I ban a dependency?'), [
    '.syncpackrc.json, How do I ban a dependency?',
  ]);
});

test('code in a tab is named by its heading and tab', () => {
  assert.deepEqual(labelsOf([heading('Default values'), tab('Short form', json()), tab('Long form', json())]), [
    'Default values, Short form',
    'Default values, Long form',
  ]);
});

test('blocks which would share a name are numbered', () => {
  assert.deepEqual(labelsOf([heading('Examples'), json(), json(), heading('Other'), json()]), [
    'Examples, part 1',
    'Examples, part 2',
    'Other',
  ]);
});

test('a label written after the fence is kept', () => {
  assert.deepEqual(labelsOf([heading('Examples'), code('ls', 'bash', 'label="List files"')]), ['List files']);
});

test('a longer command with no heading is named by the words its lines share', () => {
  const reporter = [
    '# Default human-readable output',
    'syncpack fix --reporter pretty',
    '# Machine-readable NDJSON output',
    'syncpack fix --reporter json',
    '# Pipe to jq',
    'syncpack fix --reporter json | jq \'select(.statusType == "Fixable")\'',
  ].join('\n');
  assert.equal(nameCode({ code: reporter, lang: 'bash' }), 'syncpack fix --reporter');
});

test('a short command given to the component is named by its command', () => {
  assert.equal(
    nameCode({ code: '# Set the config\nsyncpack fix --config ./x.json', lang: 'bash' }),
    'syncpack fix --config ./x.json',
  );
});
