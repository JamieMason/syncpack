import { deepEqual, equal, ok, throws } from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { addDates, describeFullText, joinCopies, readCopy, writeCopy } from '../src/agents/integration.ts';
import { writeLlmsText } from '../src/agents/links.ts';

const origin = new URL('https://syncpack.dev');

const page = ({ copy = '/command/fix.md', date = '2026-12-19' } = {}) => `<html><head>
  <link rel="canonical" href="https://syncpack.dev/command/fix/">
  ${copy ? `<link rel="alternate" type="text/markdown" href="${copy}">` : ''}
  ${date ? `<meta property="article:modified_time" content="${date}">` : ''}
  </head><body><main><h1>fix</h1><p class="lead">Fix <code>*</code> mismatches</p><p>See <a href="#status">status</a>.</p></main></body></html>`;

const fix = readCopy(page());
const lint = readCopy(page({ date: '' }).replaceAll('fix', 'lint'));

test('a copy is read from its finished page', () => {
  deepEqual(fix, {
    path: '/command/fix/',
    copyPath: '/command/fix.md',
    canonical: 'https://syncpack.dev/command/fix/',
    lastChanged: '2026-12-19',
    title: 'fix',
    content: 'Fix `*` mismatches\n\nSee [status](https://syncpack.dev/command/fix.md#status).',
  });
});

test('a page with no copy, such as the 404 page, gets none', () => {
  equal(readCopy(page({ copy: '' })), undefined);
});

test('a page with no main is an error', () => {
  throws(() => readCopy(page().replace(/<main>.*<\/main>/, '')), /no canonical or main/);
});

test('a copy starts with its address and date, as front matter', () => {
  equal(
    fix && writeCopy(fix),
    '---\nurl: https://syncpack.dev/command/fix/\nlast_updated: 2026-12-19\n---\n\n# fix\n\nFix `*` mismatches\n\nSee [status](https://syncpack.dev/command/fix.md#status).\n',
  );
  ok(lint && !writeCopy(lint).includes('last_updated'));
});

test('a section joins its copies with no front matter in the middle', () => {
  const text = joinCopies(
    'Commands',
    [fix, lint].flatMap(copy => copy ?? []),
  );
  equal(text.match(/^---$/gm), null, 'a line of dashes would read as a rule, and the line after it as a heading');
  equal(text.match(/^#{2,6} /gm), null);
  ok(text.startsWith('# Syncpack: Commands\n'));
  ok(
    text.includes(
      '# fix\n\n- URL: https://syncpack.dev/command/fix/\n- Markdown: https://syncpack.dev/command/fix.md\n- Last updated: 2026-12-19\n\nFix `*` mismatches',
    ),
  );
  ok(
    text.includes(
      '# lint\n\n- URL: https://syncpack.dev/command/lint/\n- Markdown: https://syncpack.dev/command/lint.md\n\n',
    ),
  );
});

test('each section file says how many pages it holds', () => {
  equal(
    describeFullText('Value groups', 'https://syncpack.dev/value-groups/llms-full.txt', 1, 'x'),
    '- [Value groups](https://syncpack.dev/value-groups/llms-full.txt): 1 page, 1 KB',
  );
  equal(
    describeFullText('Commands', 'https://syncpack.dev/command/llms-full.txt', 7, 'x'.repeat(2049)),
    '- [Commands](https://syncpack.dev/command/llms-full.txt): 7 pages, 3 KB',
  );
});

test('the sitemap gets the date each page last changed', () => {
  const xml =
    '<url><loc>https://syncpack.dev/command/fix/</loc></url><url><loc>https://syncpack.dev/command/lint/</loc></url>';
  equal(
    addDates(
      xml,
      [fix, lint].flatMap(copy => copy ?? []),
    ),
    '<url><loc>https://syncpack.dev/command/fix/</loc><lastmod>2026-12-19</lastmod></url><url><loc>https://syncpack.dev/command/lint/</loc></url>',
  );
});

const intro = readFileSync(new URL('../src/agents/llms-intro.md', import.meta.url), 'utf8');
const pages = [
  { path: '/', title: 'Syncpack', description: 'Home', section: 'guide' as const },
  { path: '/command/', title: 'Commands', description: 'CLI `commands`', section: 'command' as const },
  { path: '/command/fix/', title: 'fix', description: 'Fix [mismatches](/glossary/)', section: 'command' as const },
  { path: '/agents/', title: 'Agents', description: 'Agents', section: undefined },
];
const llms = writeLlmsText(intro, pages, '/.well-known/agent-skills/syncpack/SKILL.md', origin);
const links = [...llms.matchAll(/\]\((https:\/\/syncpack\.dev[^)]*)\)/g)].map(([, href]) => href ?? '');

test('llms.txt lists each page once, by its Markdown copy', () => {
  const copies = links.filter(href => href.endsWith('.md'));
  deepEqual(copies, [...new Set(copies)]);
  ok(copies.includes('https://syncpack.dev/search.md'));
  deepEqual(
    links.filter(href => !/\.(md|txt)$/.test(href)),
    [],
    'every link on the site leads to a Markdown copy or a file for agents',
  );
  ok(llms.includes('- [fix](https://syncpack.dev/command/fix.md): Fix mismatches'));
});

test('llms.txt has one section of each name', () => {
  const headings = [...llms.matchAll(/^## (.*)$/gm)].map(([, heading]) => heading);
  deepEqual(headings, [...new Set(headings)]);
  ok(headings.includes('Commands'));
});
