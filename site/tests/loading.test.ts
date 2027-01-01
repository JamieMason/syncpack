import { equal } from 'node:assert/strict';
import { test } from 'node:test';
import { prioritiseRequests } from '../src/page/loading.ts';

const preload = '<link rel="preload" href="/mono.woff2" as="font" type="font/woff2" crossorigin>';
const page = (head: string, body: string) => `<html><head>${head}</head><body>${body}</body></html>`;

test('a page which shows code announces the code font', () => {
  equal(prioritiseRequests(page('', '<code>map</code>'), '/mono.woff2'), page(preload, '<code>map</code>'));
});

test('a page which lists names in the code font announces it', () => {
  const menu = '<ul class="code"><li><a href="/command/fix/">fix</a></li></ul>';
  equal(prioritiseRequests(page('', menu), '/mono.woff2'), page(preload, menu));
});

test('a page without code does not download the code font early', () => {
  equal(prioritiseRequests(page('', '<p>Tags</p>'), '/mono.woff2'), page('', '<p>Tags</p>'));
});

test('scripts wait behind what the page needs to appear', () => {
  equal(
    prioritiseRequests(page('', '<script type="module" src="/a.js"></script>'), '/mono.woff2'),
    page('', '<script type="module" fetchpriority="low" src="/a.js"></script>'),
  );
});
