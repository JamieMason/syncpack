import { equal, ok } from 'node:assert/strict';
import { test } from 'node:test';
import { readMarkdown } from '../src/agents/markdown-section.ts';

const page = [
  '# Array.map\n\nChange each entry.\n',
  `## Examples\n\n${'example '.repeat(5000)}\n`,
  '## Returns\n\nA new array.\n',
].join('\n');

test('a page comes back whole, however long it is', () => {
  equal(readMarkdown(page), page.trim());
});

test('one section can be read by name, whatever its case', () => {
  equal(readMarkdown(page, 'returns'), '## Returns\n\nA new array.');
  equal(readMarkdown(page, 'Examples').length, '## Examples\n\n'.length + 'example '.length * 5000 - 1);
});

test('a wrong section name says which ones exist', () => {
  equal(readMarkdown(page, 'Usage'), 'This page has no "Usage" section. Its sections are: Examples, Returns.');
  equal(readMarkdown('# Title\n\nText.', 'Usage'), 'This page has no sections. Leave "section" out to read all of it.');
});

const options = [
  '## Options\n',
  '### --dry-run\n\nPreview.\n',
  '```sh\n## not a heading\nsyncpack fix --dry-run\n```\n',
  '### `--config <file>`\n\nA path.\n',
  '## `name@version`\n\nA name.\n',
].join('\n');

test('a line of a code block is not a heading', () => {
  equal(
    readMarkdown(options, '--dry-run'),
    '### --dry-run\n\nPreview.\n\n```sh\n## not a heading\nsyncpack fix --dry-run\n```',
  );
  ok(readMarkdown(options, 'not a heading').startsWith('This page has no "not a heading" section.'));
});

test('a heading on the first line can be read', () => {
  equal(readMarkdown('## Intro\n\nHello.\n\n## Next\n\nMore.', 'intro'), '## Intro\n\nHello.');
});

test('a section runs to the next heading of the same level or higher', () => {
  equal(
    readMarkdown(options, 'Options'),
    '## Options\n\n### --dry-run\n\nPreview.\n\n```sh\n## not a heading\nsyncpack fix --dry-run\n```\n\n### `--config <file>`\n\nA path.',
  );
  equal(readMarkdown(options, '--config <file>'), '### `--config <file>`\n\nA path.');
});

test('backticks in a heading make no difference', () => {
  equal(readMarkdown(options, 'name@version'), '## `name@version`\n\nA name.');
});

test('the sections listed include the headings under each', () => {
  equal(
    readMarkdown(options, 'Usage'),
    'This page has no "Usage" section. Its sections are: Options (--dry-run, --config <file>), name@version.',
  );
});
