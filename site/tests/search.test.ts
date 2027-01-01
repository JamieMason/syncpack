import { deepEqual, equal } from 'node:assert/strict';
import { test } from 'node:test';
import { type SearchEntry, search } from '../src/search/search.ts';

const entry = (title: string, section: string, summary = ''): SearchEntry => ({
  title,
  path: `/${title.toLowerCase()}/`,
  section,
  summary,
});

const entries = [
  entry('DiffersToPin', 'Status codes', 'Dependency version differs from the pinned version'),
  entry('DiffersToPinInConfigDependency', 'Status codes', 'A config dependency is not pinned'),
  entry('RefuseToPinLocal', 'Status codes', 'A local package is pinned'),
  entry('Pinned', 'Version groups', 'Pin dependencies to a version you define'),
  entry('Ignored', 'Version groups', 'Leave dependencies alone'),
  entry('Ignored', 'Semver groups', 'Leave ranges alone'),
  entry('fix', 'Commands', 'Autofix dependency version mismatches'),
  entry('sortAz', 'Configuration file', 'Sort the contents of these properties'),
];
const titles = (request: Parameters<typeof search>[1]) =>
  search(entries, request).entries.map(({ title, section }) => `${title} (${section})`);

test('a status code comes first, written as one word or as several', () => {
  for (const query of ['DiffersToPin', 'differs to pin', 'differs-to-pin'])
    equal(titles({ query })[0], 'DiffersToPin (Status codes)');
});

test('a question finds pages by their words, in any form', () => {
  equal(titles({ query: 'how do I pin a version' })[0], 'Pinned (Version groups)');
  equal(titles({ query: 'sort az' })[0], 'sortAz (Configuration file)');
});

test('a section keeps only its own pages', () => {
  deepEqual(titles({ query: 'ignored', section: 'Semver groups' }), ['Ignored (Semver groups)']);
  deepEqual(titles({ query: '', section: 'Commands' }), ['fix (Commands)']);
});

test('words nothing matches are reported', () => {
  deepEqual(search(entries, { query: 'pin zebra' }).missedWords, ['zebra']);
  deepEqual(search(entries, { query: '' }), { entries: [], missedWords: [] });
});

test('a singular word finds a page which uses the plural', () => {
  const pages = [
    entry('Banned', 'Version groups', 'Prevent specific dependencies from being used anywhere'),
    entry('IsBanned', 'Status codes', 'Dependency is banned'),
    entry('sortAz', 'Configuration file', 'Sort the contents of these properties'),
  ];
  const paths = (query: string) => search(pages, { query }).entries.map(({ path }) => path);
  deepEqual(paths('ban a dependency'), ['/banned/', '/isbanned/']);
  deepEqual(paths('property'), ['/sortaz/']);
  deepEqual(paths('properties'), ['/sortaz/']);
});

test('a word keeps its meaning when it only looks like it has a suffix', () => {
  const pages = [
    entry('strict', 'Configuration file', 'Report Suspect status codes as errors'),
    entry('specifierTypes', 'Configuration file', 'Which specifiers to check'),
    entry('customTypes', 'Configuration file', 'Read a string from a property of package.json'),
  ];
  const paths = (query: string) => search(pages, { query }).entries.map(({ path }) => path);
  deepEqual(paths('string'), ['/customtypes/']);
  deepEqual(paths('speed'), []);
  deepEqual(paths('missing'), []);
});

test('a word of one letter or a common word alone finds nothing', () => {
  for (const query of ['a', 'c', 'c++', 'the']) {
    equal(search(entries, { query }).entries.length, 0, query);
    deepEqual(search(entries, { query }).missedWords, [query.replace(/\W/g, '')], query);
  }
  equal(titles({ query: 'pin c' })[0], 'Pinned (Version groups)');
});

test('a common word which starts a name still finds it', () => {
  const pages = [entry('IsBanned', 'Status codes', 'Dependency is banned'), entry('Banned', 'Version groups', 'It is')];
  deepEqual(
    search(pages, { query: 'is' }).entries.map(({ title }) => title),
    ['IsBanned'],
  );
});
