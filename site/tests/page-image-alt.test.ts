import { equal } from 'node:assert/strict';
import { test } from 'node:test';
import { describeCard } from '../src/page/image-alt.ts';

test('the title and the summary read as two sentences', () => {
  equal(describeCard('fix', 'Fix every mismatch.'), 'fix. Fix every mismatch.');
});

test('a question keeps its question mark, without a full stop after it', () => {
  equal(
    describeCard('How do I stop a dependency being used in my monorepo?', 'Add a banned version group.'),
    'How do I stop a dependency being used in my monorepo? Add a banned version group.',
  );
  equal(describeCard('Done!', 'Next.'), 'Done! Next.');
});
