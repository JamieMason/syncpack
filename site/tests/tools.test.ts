import { deepEqual, equal, ok } from 'node:assert/strict';
import { test } from 'node:test';
import type { Library } from '../src/agents/library.ts';
import { type ModelContext, registerTools } from '../src/agents/register.ts';
import type { SearchAnswer } from '../src/agents/search-docs.ts';
import { createPageTools } from '../src/agents/tools.ts';
import type { SearchEntry } from '../src/search/search.ts';

const origin = 'https://docs.example.org';
const entry = (title: string, path: string, section: string): SearchEntry => ({
  title,
  path,
  section,
  summary: `About ${title}. More about it.`,
});
const entries: SearchEntry[] = [
  entry('fix', '/command/fix/', 'Commands'),
  entry('Highest Semver', '/version-groups/highest-semver/', 'Version groups'),
  entry('Glossary', '/glossary/', 'Reference'),
  entry('DiffersToPin', '/status/differs-to-pin/', 'Status codes'),
  entry('Ignored', '/version-groups/ignored/', 'Version groups'),
  entry('Ignored', '/semver-groups/ignored/', 'Semver groups'),
  ...Array.from({ length: 20 }, (_, index) =>
    entry(`sortThing${index}`, `/config/sort-thing-${index}/`, 'Configuration file'),
  ),
];
const files = new Map([
  ['/index.md', '# Getting started'],
  ['/command/fix.md', '# fix\n\n## Examples\n\nsyncpack fix\n\n## Options\n\nMany.'],
  ['/status/differs-to-pin.md', '# DiffersToPin\n\nIt differs.'],
  ['/glossary.md', '# Glossary\n\n## Key\n\nA key.'],
  ['/search.md', '# Search\n\nEvery page, listed.'],
]);

/** Behave as the browser's fetch does: reject when cancelled or offline. */
const serve = async (path: string, { signal }: { signal: AbortSignal | null }) => {
  await Promise.resolve();
  if (signal?.aborted) throw new DOMException('The operation was aborted.', 'AbortError');
  if (path === '/offline.md') throw new TypeError('Failed to fetch');
  return new Response(files.get(path) ?? '', { status: files.has(path) ? 200 : 404 });
};

const library: Library = {
  origin,
  fetch: serve,
  loadEntries: async () => entries,
};

function visit(address = '/command/fix/', overrides: Partial<Library> = {}) {
  const opened: string[] = [];
  const { pathname, search, hash } = new URL(address, origin);
  const tools = createPageTools(
    { ...library, ...overrides },
    { pathname, search, hash, assign: url => opened.push(String(url)) },
  );
  const call = (name: string, input: Record<string, unknown>, options?: { signal: AbortSignal }) => {
    const tool = tools.find(candidate => candidate.name === name);
    if (!tool) throw new Error(`No tool called ${name}`);
    return tool.execute(input, options);
  };
  return {
    tools,
    opened,
    call,
    search: async (input: Record<string, unknown>) => (await call('search_docs', input)) as SearchAnswer,
    read: (page: string, section?: string) => call('read_page', { pages: [page], section }),
  };
}

test('a section keeps a search to its own pages', async () => {
  const { search } = visit();
  const found = await search({ query: 'ignored', section: 'semver groups' });
  deepEqual(
    found.results.map(({ path }) => path),
    ['/semver-groups/ignored/'],
  );
  const unknown = await search({ section: 'Plugins' });
  ok(unknown.advice?.startsWith('Not a section: Plugins.'));
});

test('a search without results says what to change', async () => {
  const { search } = visit();
  const elsewhere = await search({ query: 'DiffersToPin', section: 'Commands' });
  equal(elsewhere.advice, 'Nothing in Commands matches. Without the section there are 1.');
  const missing = await search({ query: 'zebra' });
  ok(missing.advice?.includes('Try another word'));
  equal((await search({})).advice, 'Pass a query, a section or both.');
});

test('following next_page reaches every result once', async () => {
  const { search } = visit();
  const paths: string[] = [];
  let page: number | undefined = 1;
  while (page) {
    const answer: SearchAnswer = await search({ query: 'sort thing', page_number: page });
    paths.push(...answer.results.map(({ path }) => path));
    page = answer.next_page;
  }
  equal(paths.length, 20);
  equal(new Set(paths).size, 20);
  equal((await search({ query: 'sort thing', page_number: 9 })).advice, 'The last page is 3.');
});

test('a page is read whole, from a name, a path or a link', async () => {
  const { read, call } = visit();
  const whole = files.get('/status/differs-to-pin.md');
  for (const reference of [
    'DiffersToPin',
    'differs-to-pin',
    '/status/differs-to-pin/',
    '/status/differs-to-pin.md',
    `${origin}/status/differs-to-pin/#fix`,
  ])
    equal(await read(reference), whole, reference);
  equal(await read('/'), '# Getting started');
  equal(await read('fix', 'Examples'), '## Examples\n\nsyncpack fix');
  // With no page, read the one which is open.
  equal(await call('read_page', {}), files.get('/command/fix.md'));
});

test('a name several pages share offers a choice', async () => {
  const { read } = visit();
  equal(
    await read('Ignored'),
    '"Ignored" could be Ignored (/version-groups/ignored/), Ignored (/semver-groups/ignored/). Use one of those paths.',
  );
});

test('only pages of this site can be read or opened', async () => {
  const { read, call, opened } = visit();
  for (const reference of [
    'https://evil.example/command/fix/',
    '//evil.example/command/fix/',
    'javascript:alert(1)',
    'https://docs.example.org.evil.example/',
  ]) {
    const problem = `"${reference}" is on another site. Use a path from search_docs.`;
    equal(await read(reference), problem);
    equal(await call('open_page', { page: reference }), problem);
  }
  equal(await call('open_page', { page: '/nope/' }), 'No page at "/nope/". Call search_docs to find its path.');
  deepEqual(opened, []);
});

test('a page opens once it is known to exist, unless it is open already', async () => {
  const { call, opened } = visit();
  equal(await call('open_page', { page: 'fix' }), '/command/fix/ is already open.');
  const signal = AbortSignal.abort();
  equal(await call('open_page', { page: 'DiffersToPin' }, { signal }), 'Cancelled. No page was opened.');
  deepEqual(opened, []);
  equal(await call('open_page', { page: 'DiffersToPin' }), 'Opening /status/differs-to-pin/');
  deepEqual(opened, ['/status/differs-to-pin/']);
});

test('names and descriptions stay within the lengths Chrome recommends', () => {
  const { tools } = visit();
  for (const { name, description, inputSchema } of tools) {
    ok(name.length <= 30, name);
    ok(description.length <= 500, name);
    const { properties } = inputSchema as unknown as {
      properties: Record<string, { description?: string }>;
    };
    for (const [parameter, { description: text = '' }] of Object.entries(properties))
      ok(parameter.length <= 30 && text.length <= 150, `${name} ${parameter}`);
  }
});

test('one refused tool withdraws them all', async () => {
  const signals: AbortSignal[] = [];
  const modelContext: ModelContext = {
    registerTool(_, { signal }) {
      signals.push(signal);
      if (signals.length === 2) throw new Error('refused');
    },
  };
  await registerTools(modelContext, visit().tools).then(
    () => ok(false, 'registration should fail'),
    (error: Error) => equal(error.message, 'refused'),
  );
  equal(signals.length, 2);
  ok(signals.every(({ aborted }) => aborted));
});

test('a failed fetch, a broken index or a cancelled call returns advice', async () => {
  const broken = visit('/command/fix/', {
    loadEntries: () => Promise.reject(new Error('The search index gave status 500')),
  });
  equal((await broken.search({ query: 'fix' })).advice, 'The search index could not be loaded. Try again in a moment.');
  // A path can be read without the index.
  equal(await broken.read('/status/differs-to-pin/'), files.get('/status/differs-to-pin.md'));
  ok(String(await broken.read('DiffersToPin')).startsWith('The search index could not be loaded, so "DiffersToPin"'));
  const { call, opened } = visit();
  const offline = 'The page could not be loaded. Check the connection and try again.';
  equal(await call('read_page', { pages: ['/offline/'] }), offline);
  equal(await call('open_page', { page: '/offline/' }), offline);
  // One failed page keeps the pages which loaded.
  equal(
    await call('read_page', { pages: ['/offline/', 'DiffersToPin'] }),
    `Page: /offline/\n\n${offline}\n\n---\n\nPage: DiffersToPin\n\n# DiffersToPin\n\nIt differs.`,
  );
  const signal = AbortSignal.abort();
  equal(await call('read_page', { pages: ['DiffersToPin'] }, { signal }), 'Cancelled.');
  equal(await call('open_page', { page: 'DiffersToPin' }, { signal }), 'Cancelled. No page was opened.');
  deepEqual(opened, []);
});

test('links to the public site work on any origin', async () => {
  const { read } = visit();
  const whole = files.get('/status/differs-to-pin.md');
  for (const reference of [
    'https://syncpack.dev/status/differs-to-pin.md',
    'http://syncpack.dev/status/differs-to-pin/',
    'https://www.syncpack.dev/status/differs-to-pin/',
  ])
    equal(await read(reference), whole, reference);
  equal(await read('workspace:*'), 'No page at "workspace:*". Call search_docs to find its path.');
});

test('a link to a heading opens at that heading', async () => {
  const glossary = visit('/glossary/');
  equal(await glossary.call('open_page', { page: 'https://syncpack.dev/glossary.md#key' }), 'Opening /glossary/#key');
  deepEqual(glossary.opened, ['/glossary/#key']);
  const elsewhere = visit();
  equal(await elsewhere.call('open_page', { page: '/glossary/#key' }), 'Opening /glossary/#key');
  deepEqual(elsewhere.opened, ['/glossary/#key']);
  const atKey = visit('/glossary/#key');
  equal(await atKey.call('open_page', { page: '/glossary/#key' }), '/glossary/#key is already open.');
  deepEqual(atKey.opened, []);
});

test('one page given several ways is read once', async () => {
  const { call } = visit();
  equal(
    await call('read_page', { pages: ['fix', '/command/fix/', 'https://syncpack.dev/command/fix.md'] }),
    files.get('/command/fix.md'),
  );
});

test('an open page with nothing to read says what to do', async () => {
  equal(
    await visit('/search/?q=lint').call('read_page', {}),
    'The open page shows search results for "lint". Call search_docs with that query to get them.',
  );
  equal(
    await visit('/nope/').call('read_page', {}),
    'The open page, /nope/, is not a page of the documentation. Call search_docs to find one.',
  );
});

test('a search with arguments it cannot use says so', async () => {
  const { search } = visit();
  ok((await search({ query: 'fix', section: 5 })).advice?.startsWith('Not a section: 5.'));
  ok((await search({ section: { label: 'Commands' } })).advice?.startsWith('Not a section: {"label":"Commands"}.'));
  for (const page_number of [0, -3, 'abc', 1.9])
    equal(
      (await search({ query: 'sort thing', page_number })).advice,
      'page_number is a whole number from 1, such as next_page from the last answer.',
      String(page_number),
    );
});

test('a query without words lists names, as a section alone does', async () => {
  const { search } = visit();
  const found = await search({ query: '?!', section: 'Configuration file' });
  equal(found.results.length, 20);
  ok(found.results.every(result => !('summary' in result)));
});

test('advice repeats each missed word once and keeps long queries short', async () => {
  const { search } = visit();
  equal((await search({ query: 'fix zebra zebra' })).advice, 'No result mentions zebra. These are the closest.');
  const long = 'zebra'.repeat(100);
  ok(((await search({ query: `fix ${long}` })).advice?.length ?? 0) < 200);
  ok(((await search({ query: long })).advice?.length ?? 0) < 200);
});

test('read_page says its section is a heading, not a site section', () => {
  const read = visit().tools.find(({ name }) => name === 'read_page');
  if (!read) throw new Error('No tool called read_page');
  const { properties } = read.inputSchema as unknown as { properties: Record<string, { description: string }> };
  ok(properties.section?.description.includes('Not a site section'));
});
