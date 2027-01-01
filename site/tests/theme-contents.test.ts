import { deepEqual } from 'node:assert/strict';
import { test } from 'node:test';
import { getContents } from '../src/theme/contents.ts';

const heading = (depth: number, text: string) => ({ depth, slug: text.toLowerCase(), text });

test('a section lists the headings below it', () => {
  const headings = [heading(2, 'Configuration'), heading(3, 'dependencies'), heading(3, 'packages')];
  deepEqual(getContents(headings), [
    { ...heading(2, 'Configuration'), children: [heading(3, 'dependencies'), heading(3, 'packages')] },
  ]);
});

test('a page with one section and no headings below it has nothing to list', () => {
  deepEqual(getContents([heading(2, 'Configuration')]), []);
});

test('a page with no sections has nothing to list', () => {
  deepEqual(getContents([]), []);
});

test('headings below the third level stay out of the list', () => {
  const headings = [heading(2, 'Options'), heading(3, 'source'), heading(4, 'Examples'), heading(2, 'Related')];
  deepEqual(getContents(headings), [
    { ...heading(2, 'Options'), children: [heading(3, 'source')] },
    { ...heading(2, 'Related'), children: [] },
  ]);
});

test('a heading followed by a badge is listed without the space before it', () => {
  const [section] = getContents([
    { depth: 2, slug: 'options', text: 'Options' },
    { depth: 3, slug: 'dependencies', text: 'dependencies ' },
  ]);
  deepEqual(section?.children[0]?.text, 'dependencies');
});
