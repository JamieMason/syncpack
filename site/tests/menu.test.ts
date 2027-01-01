import { deepEqual, equal } from 'node:assert/strict';
import { test } from 'node:test';
import type { DocPage } from '../src/docs.ts';
import { getMenu } from '../src/menus/menu.ts';
import { paths } from '../src/paths.ts';

const page = (path: string, title: string, section: DocPage['section']): DocPage => ({
  path,
  title,
  description: title,
  section,
  isIndex: false,
  order: 0,
  status: undefined,
  topic: undefined,
  badge: undefined,
  sources: [],
});

const pages = [page('/command/fix/', 'fix', 'command'), page('/status/differs-to-pin/', 'DiffersToPin', 'status')];

test('a command has the menu of the commands, which leads back to every page', () => {
  const menu = getMenu('/command/fix/', pages);
  equal(menu.up?.path, paths.home);
  deepEqual(
    menu.sections.flatMap(({ links }) => links.map(({ path }) => path)),
    ['/command/fix/'],
  );
});

// The page for a missing address has a menu too, whatever the address is.
test('an address with no page gets the main menu', () => {
  const main = getMenu(paths.home, pages);
  for (const pathname of ['/nope/', '/command/nope/styles.css.map']) deepEqual(getMenu(pathname, pages), main);
});
