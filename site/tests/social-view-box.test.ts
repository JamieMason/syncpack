import { equal, throws } from 'node:assert/strict';
import { test } from 'node:test';
import { readViewBox } from '../src/social/view-box.ts';

test('a logo with only a size scales from that size', () => {
  equal(
    readViewBox('<svg xmlns="http://www.w3.org/2000/svg" width="1784" height="1601"><path/></svg>'),
    '0 0 1784 1601',
  );
});

test('a logo with a view box keeps it', () => {
  equal(readViewBox('<svg viewBox="0 0 10 20" width="100" height="200"></svg>'), '0 0 10 20');
});

test('a logo with neither is refused, as it would not scale', () => {
  throws(() => readViewBox('<svg><path/></svg>'), /view box/);
});
