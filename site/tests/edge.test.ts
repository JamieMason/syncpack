import { equal, ok } from 'node:assert/strict';
import { test } from 'node:test';
import { serve } from '../src/edge/serve.ts';

const files = new Map([
  ['/', 'home page'],
  ['/index.md', 'home copy'],
  ['/command/fix/', 'fix page'],
  ['/command/fix.md', 'fix copy'],
  ['/llms.txt', 'list'],
  ['/command/llms-full.txt', 'command docs'],
  ['/.well-known/ai-catalog.json', '{}'],
  ['/.well-known/ard.json', '{}'],
  ['/.well-known/agent-skills/syncpack/SKILL.md', 'skill'],
  ['/_astro/app.abc123.js', 'script'],
]);
const read = (url: URL) => {
  const body = files.get(url.pathname);
  return Promise.resolve(new Response(body ?? 'not found', { status: body ? 200 : 404 }));
};
const get = (path: string, accept = 'text/html') => {
  const request = new Request(`https://docs.example${path}`, { headers: { Accept: accept } });
  return serve(request, { next: () => read(new URL(request.url)), fetch: read });
};

test('a browser gets HTML and a client which asks for Markdown gets Markdown', async () => {
  const browser = 'text/html,application/xhtml+xml,*/*;q=0.8';
  equal(await (await get('/command/fix/', browser)).text(), 'fix page');
  equal(await (await get('/command/fix/', '*/*')).text(), 'fix page');
  equal(await (await get('/command/fix/', 'text/markdown')).text(), 'fix copy');
  equal(await (await get('/', 'text/markdown, text/html, */*')).text(), 'home copy');
});

test('the preferred type wins, and a type with no weight is refused', async () => {
  equal(await (await get('/', 'text/html, text/markdown;q=0.5')).text(), 'home page');
  equal(await (await get('/', 'text/html;q=0.5, text/markdown;q=0.9')).text(), 'home copy');
  equal(await (await get('/', 'text/markdown;q=0, */*')).text(), 'home page');
});

test('a wildcard gives HTML its weight, and the most specific range wins', async () => {
  equal(await (await get('/', 'text/markdown;q=0.5, */*')).text(), 'home page');
  equal(await (await get('/', 'text/markdown;q=0.5, text/*')).text(), 'home page');
  equal(await (await get('/', 'text/markdown, text/*;q=0.5')).text(), 'home copy');
  equal(await (await get('/', 'text/html;q=0.1, text/markdown;q=0.5, */*')).text(), 'home copy');
  equal(await (await get('/', 'text/*')).text(), 'home page');
});

test('caches keep both versions of a page apart', async () => {
  equal((await get('/')).headers.get('Vary'), 'Accept');
  equal((await get('/', 'text/markdown')).headers.get('Vary'), 'Accept');
});

test('a copy is Markdown and names its page as the canonical address', async () => {
  const copy = await get('/command/fix.md');
  equal(copy.headers.get('Content-Type'), 'text/markdown; charset=utf-8');
  equal(copy.headers.get('Link'), '</command/fix/>; rel="canonical"');
  equal((await get('/index.md')).headers.get('Link'), '</>; rel="canonical"');
  equal((await get('/', 'text/markdown')).headers.get('Content-Type'), 'text/markdown; charset=utf-8');
});

test('a missing page stays a 404 with the security headers', async () => {
  const response = await get('/nope/', 'text/markdown');
  equal(response.status, 404);
  const policy = response.headers.get('Content-Security-Policy');
  ok(policy?.split('; ').includes("default-src 'none'"));
});

test('a missing copy is the 404 page, not Markdown with a canonical address', async () => {
  const response = await get('/nope.md');
  equal(response.status, 404);
  ok(!response.headers.get('Content-Type')?.startsWith('text/markdown'));
  equal(response.headers.get('Link'), null);
});

test('only a hashed file which exists may be cached for good', async () => {
  const script = await get('/_astro/app.abc123.js');
  equal(script.headers.get('Cache-Control'), 'public, max-age=31536000, immutable');
  equal(script.headers.get('X-Content-Type-Options'), 'nosniff');
  const missing = await get('/_astro/app.missing.js');
  equal(missing.status, 404);
  equal(missing.headers.get('Cache-Control'), null);
  equal(missing.headers.get('X-Content-Type-Options'), 'nosniff');
});

test('Google Analytics may load and report', async () => {
  const policy = (await get('/')).headers.get('Content-Security-Policy') ?? '';
  ok(/script-src [^;]*https:\/\/\*\.googletagmanager\.com/.test(policy));
  ok(/connect-src [^;]*https:\/\/\*\.google-analytics\.com/.test(policy));
});

test('search engines leave out the files which repeat other pages', async () => {
  equal((await get('/command/llms-full.txt')).headers.get('X-Robots-Tag'), 'noindex');
  equal((await get('/llms.txt')).headers.get('X-Robots-Tag'), null);
});

test('clients on other sites may read the catalogue, at either address', async () => {
  for (const path of ['/.well-known/ai-catalog.json', '/.well-known/ard.json']) {
    const catalogue = await get(path);
    equal(catalogue.headers.get('Content-Type'), 'application/ai-catalog+json', path);
    equal(catalogue.headers.get('Access-Control-Allow-Origin'), '*', path);
  }
});

test('clients on other sites may read the skill which the catalogue names', async () => {
  const skill = await get('/.well-known/agent-skills/syncpack/SKILL.md');
  equal(skill.headers.get('Access-Control-Allow-Origin'), '*');
  equal(skill.headers.get('Content-Type'), 'text/markdown; charset=utf-8');
});
