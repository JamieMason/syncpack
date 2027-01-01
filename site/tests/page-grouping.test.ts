import { equal } from 'node:assert/strict';
import { test } from 'node:test';
import { findMissingGrouping } from '../src/page/grouping.ts';

const page = { isIndex: false, status: undefined, topic: undefined } as const;

test('a status page without a status is refused', () => {
  equal(findMissingGrouping({ ...page, section: 'status' }), 'status');
  equal(findMissingGrouping({ ...page, section: 'status', status: 'fixable' }), undefined);
});

test('a question without a topic is refused', () => {
  equal(findMissingGrouping({ ...page, section: 'faq' }), 'topic');
  equal(findMissingGrouping({ ...page, section: 'faq', topic: 'versions' }), undefined);
});

test('the pages which list them, and other pages, need neither', () => {
  equal(findMissingGrouping({ ...page, section: 'status', isIndex: true }), undefined);
  equal(findMissingGrouping({ ...page, section: 'command' }), undefined);
});
