import { equal, throws } from 'node:assert/strict';
import { test } from 'node:test';
import { getLastChanged, readHistory } from '../src/page/last-changed.ts';

const dates = new Map([
  ['site/src/content/docs/command/fix.mdx', '2026-11-02'],
  ['site/src/_partials/option/dry-run.mdx', '2026-12-19'],
]);

test('a page is as recent as the newest file it is made from', () => {
  equal(getLastChanged(['site/src/content/docs/command/fix.mdx'], dates), '2026-11-02');
  equal(
    getLastChanged(['site/src/content/docs/command/fix.mdx', 'site/src/_partials/option/dry-run.mdx'], dates),
    '2026-12-19',
  );
});

test('a page which was never committed has no date', () => {
  equal(getLastChanged(['site/src/new.mdx'], dates), undefined);
});

test('the history keeps the newest date of each file', () => {
  const log = ':2026-12-30\nsite/src/a.mdx\n\n:2026-12-01\nsite/src/a.mdx\nsite/src/b.mdx\n';
  const history = readHistory((...args) => (args[0] === 'rev-parse' ? 'false\n' : log));
  equal(history.get('site/src/a.mdx'), '2026-12-30');
  equal(history.get('site/src/b.mdx'), '2026-12-01');
});

test('a shallow clone is refused, as it would date every page the same', () => {
  throws(() => readHistory(() => 'true\n'), /full git history/);
});
