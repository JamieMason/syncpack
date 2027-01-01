import { deepEqual } from 'node:assert/strict';
import { test } from 'node:test';
import type { DocPage } from '../src/docs.ts';
import { getTrail } from '../src/page/trail.ts';
import { paths } from '../src/paths.ts';

const page = (path: string, title: string, section: DocPage['section'], isIndex = false): DocPage => ({
  path,
  title,
  description: title,
  section,
  isIndex,
  order: 0,
  status: undefined,
  topic: undefined,
  badge: undefined,
  sources: [],
});

const names = (found: DocPage) => getTrail(found).map(({ name }) => name);

test('a group sits under the configuration file, as the menu nests it', () => {
  deepEqual(names(page('/version-groups/banned/', 'Banned', 'version-groups')), [
    'Configuration file',
    'Version groups',
    'Banned',
  ]);
  deepEqual(names(page('/version-groups/', 'Version groups', 'version-groups', true)), [
    'Configuration file',
    'Version groups',
  ]);
  deepEqual(names(page('/value-groups/', 'Value groups', 'value-groups', true)), [
    'Configuration file',
    'Value groups',
  ]);
});

test('a reference page sits under Reference, whatever its address', () => {
  deepEqual(names(page('/dependency-types/', 'Dependency types', 'reference')), ['Reference', 'Dependency types']);
  deepEqual(names(page('/status/differs-to-pin/', 'DiffersToPin', 'status')), [
    'Reference',
    'Status codes',
    'DiffersToPin',
  ]);
});

test('each crumb leads to the page it names', () => {
  deepEqual(getTrail(page('/command/fix/', 'fix', 'command')), [
    { name: 'Commands', path: '/command/' },
    { name: 'fix', path: '/command/fix/' },
  ]);
});

test('a page at the top of the menu has no trail', () => {
  deepEqual(names(page('/command/', 'Commands', 'command', true)), []);
  deepEqual(names(page(paths.home, 'Syncpack', undefined)), []);
  deepEqual(names(page(paths.faq, 'FAQ', 'faq', true)), []);
});
