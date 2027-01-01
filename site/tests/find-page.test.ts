import { deepEqual } from 'node:assert/strict';
import { test } from 'node:test';
import { findPage } from '../src/agents/find-page.ts';
import type { SearchEntry } from '../src/search/search.ts';

const origin = 'https://syncpack.dev';
const entries: SearchEntry[] = [
  { title: 'DiffersToPin', path: '/status/differs-to-pin/', section: 'Status codes', summary: '' },
  { title: 'sortAz', path: '/config/sort-az/', section: 'Configuration file', summary: '' },
  { title: 'Ignored', path: '/version-groups/ignored/', section: 'Version groups', summary: '' },
  { title: 'Ignored', path: '/semver-groups/ignored/', section: 'Semver groups', summary: '' },
  { title: 'fix', path: '/command/fix/', section: 'Commands', summary: '' },
  { title: 'Highest Semver', path: '/version-groups/highest-semver/', section: 'Version groups', summary: '' },
  { title: 'Migrate to 15', path: '/guide/migrate-v15/', section: 'Guides', summary: '' },
  {
    title: 'How do I require workspace:* for local packages?',
    path: '/faq/pnpm-workspace-protocol/',
    section: 'FAQ',
    summary: '',
  },
];
const find = (reference: string, from = origin) => findPage(reference, entries, from);
const page = (path: string, hash = '') => ({ kind: 'page', path, hash });

test('a name finds its page, however it is written', () => {
  for (const name of ['DiffersToPin', 'differs-to-pin', 'differs_to_pin'])
    deepEqual(find(name), page('/status/differs-to-pin/'));
  deepEqual(find('sortaz'), page('/config/sort-az/'));
});

test('a title with spaces finds its page', () => {
  for (const name of ['Highest Semver', 'highest semver'])
    deepEqual(find(name), page('/version-groups/highest-semver/'), name);
  deepEqual(find('How do I require workspace:* for local packages?'), page('/faq/pnpm-workspace-protocol/'));
});

test('the last part of a path finds its page', () => {
  deepEqual(find('migrate-v15'), page('/guide/migrate-v15/'));
  deepEqual(find('pnpm-workspace-protocol'), page('/faq/pnpm-workspace-protocol/'));
  deepEqual(find('fix.md'), page('/command/fix/'));
});

test('a name several pages share gives a choice', () => {
  const found = find('ignored');
  deepEqual(found.kind === 'choice' && found.entries.map(({ path }) => path), [
    '/version-groups/ignored/',
    '/semver-groups/ignored/',
  ]);
});

test('a path or link becomes the page it names', () => {
  deepEqual(find('/command/fix.md'), page('/command/fix/'));
  deepEqual(find('https://syncpack.dev/command/fix/#options'), page('/command/fix/', '#options'));
  for (const home of ['/index.md', 'index', 'index.md', '/index', '/index/', '/'])
    deepEqual(find(home), page('/'), home);
});

test('the public site, its other forms and the open origin are this site', () => {
  for (const link of [
    'http://syncpack.dev/command/fix/',
    'https://www.syncpack.dev/command/fix/',
    'http://www.syncpack.dev/command/fix/',
    'syncpack.dev/command/fix/',
    'www.syncpack.dev/command/fix.md',
  ])
    deepEqual(find(link), page('/command/fix/'), link);
  deepEqual(find('https://syncpack.dev/command/fix.md', 'http://localhost:4321'), page('/command/fix/'));
  deepEqual(find('http://localhost:4321/command/fix/', 'http://localhost:4321'), page('/command/fix/'));
});

test('a name with a colon is not another site', () => {
  deepEqual(find('workspace:*'), { kind: 'missing' });
});

test('a link to another site is refused', () => {
  for (const link of [
    'https://example.com/command/fix/',
    'https://syncpack.dev.example.com/',
    'https://syncpack.dev:8080/',
    'javascript:alert(1)',
  ])
    deepEqual(find(link), { kind: 'other-site' }, link);
});
