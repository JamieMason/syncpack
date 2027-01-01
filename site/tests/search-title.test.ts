import { equal, ok } from 'node:assert/strict';
import { test } from 'node:test';
import { getSearchTitle } from '../src/page/search-title.ts';

test('a title says what the page is, so pages with one name differ', () => {
  equal(getSearchTitle({ path: '/command/fix/', title: 'fix', section: 'command' }), 'syncpack fix command | Syncpack');
  const ignored = ['version-groups', 'semver-groups', 'update-groups'] as const;
  const titles = ignored.map(section => getSearchTitle({ path: `/${section}/ignored/`, title: 'Ignored', section }));
  equal(new Set(titles).size, ignored.length);
});

test('a title too long for search results is left as the name', () => {
  equal(
    getSearchTitle({ path: '/status/differs-to-pin/', title: 'DiffersToPin', section: 'status' }),
    'DiffersToPin status code | Syncpack',
  );
  equal(
    getSearchTitle({
      path: '/status/is-highest-or-lowest-semver-over-semver-range/',
      title: 'IsHighestOrLowestSemverOverSemverRange',
      section: 'status',
    }),
    'IsHighestOrLowestSemverOverSemverRange | Syncpack',
  );
});

test('every title fits in a search result', () => {
  const pages = [
    { path: '/', title: 'Syncpack', section: undefined },
    { path: '/faq/', title: 'FAQ', section: 'faq' },
    { path: '/version-groups/', title: 'Version groups', section: 'version-groups' },
    { path: '/specifier-types/', title: 'Specifier types', section: 'reference' },
    { path: '/command/', title: 'Commands', section: 'command' },
    {
      path: '/faq/keep-related-packages-in-step/',
      title: 'How do I keep related packages such as react and react-dom on the same version?',
      section: 'faq',
    },
  ] as const;
  for (const page of pages) ok(getSearchTitle(page).length <= 60, getSearchTitle(page));
});

test('a title with no room for the site name goes without it', () => {
  const title = 'How do I stop the root package.json having dependencies?';
  equal(getSearchTitle({ path: '/faq/ban-root-dependencies/', title, section: 'faq' }), title);
});
