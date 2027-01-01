import { deepEqual } from 'node:assert/strict';
import { test } from 'node:test';
import { findPartials } from '../src/page/sources.ts';

const files: Record<string, string> = {
  'option/source.mdx':
    'import Code from "@components/Code.astro";\nimport How from "@partials/how-packages-are-resolved.mdx";\n',
  'how-packages-are-resolved.mdx': 'Packages are found by globs.',
  'severity/group-section.mdx': 'import { KEYS } from "@partials/severity/keys.js";\n',
  'severity/keys.js': 'export const KEYS = {};',
  'a.mdx': 'import B from "@partials/b.mdx";',
  'b.mdx': 'import A from "@partials/a.mdx";',
};
const read = (file: string) => files[file] ?? '';

test('a page depends on the partials its partials import', () => {
  deepEqual(findPartials('import Source from "@partials/option/source.mdx";', read), [
    'option/source.mdx',
    'how-packages-are-resolved.mdx',
  ]);
});

test('a partial may import a file which is not MDX', () => {
  deepEqual(findPartials("import Keys from '@partials/severity/group-section.mdx';", read), [
    'severity/group-section.mdx',
    'severity/keys.js',
  ]);
});

test('partials which import each other are each listed once', () => {
  deepEqual(findPartials('import A from "@partials/a.mdx";', read), ['a.mdx', 'b.mdx']);
});
