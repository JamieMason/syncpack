import { equal } from 'node:assert/strict';
import { test } from 'node:test';
import { countShown, describeResults } from '../src/search/describe-results.ts';

test('a section listed without a query shows every page in it', () => {
  equal(countShown(103, { hasQuery: false, isShowingAll: false }), 103);
  equal(describeResults({ count: 103, shown: 103, missedWords: [], hasSection: true }), '103 results');
});

test('a query with many results shows the closest, until asked for all', () => {
  equal(countShown(103, { hasQuery: true, isShowingAll: false }), 50);
  equal(countShown(103, { hasQuery: true, isShowingAll: true }), 103);
  equal(countShown(12, { hasQuery: true, isShowingAll: false }), 12);
  equal(
    describeResults({ count: 103, shown: 50, missedWords: [], hasSection: false }),
    '103 results. Showing the closest 50.',
  );
});

test('only a chosen section is worth widening', () => {
  equal(
    describeResults({ count: 0, shown: 0, missedWords: ['zebra'], hasSection: false }),
    'Nothing matches. Try another word.',
  );
  equal(
    describeResults({ count: 0, shown: 0, missedWords: ['zebra'], hasSection: true }),
    'Nothing matches. Try another word, or search every section.',
  );
});

test('a query of only vague words says why it finds nothing', () => {
  equal(
    describeResults({ count: 0, shown: 0, missedWords: ['a'], hasSection: false }),
    'Nothing matches. Words of one letter and common words such as “the” are too vague to search for. Try another word.',
  );
});
