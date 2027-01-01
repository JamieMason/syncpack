import { equal } from 'node:assert/strict';
import { test } from 'node:test';
import type { DocPage } from '../src/docs.ts';
import { getStructuredData } from '../src/page/structured-data.ts';

const page = (path: string, section: DocPage['section'], isIndex: boolean): DocPage => ({
  path,
  title: path,
  description: path,
  section,
  isIndex,
  order: 0,
  status: undefined,
  topic: undefined,
  badge: undefined,
  sources: [],
});

const describe = (described: DocPage, members: DocPage[]) =>
  getStructuredData({
    page: described,
    description: '',
    lastChanged: undefined,
    trail: [],
    members,
    toUrl: path => new URL(path, 'https://syncpack.dev').href,
  })['@graph'][0];

test('a page which lists the pages of its section is a collection of them', () => {
  const listed = describe(page('/semver-groups/', 'semver-groups', true), [
    page('/semver-groups/ignored/', 'semver-groups', false),
  ]);
  equal(listed?.['@type'], 'CollectionPage');
});

test('a section page which lists no pages is an article', () => {
  equal(describe(page('/value-groups/', 'value-groups', true), [])?.['@type'], 'TechArticle');
});
