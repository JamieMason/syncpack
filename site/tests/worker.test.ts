import { equal } from 'node:assert/strict';
import { test } from 'node:test';
import worker from '../src/edge/worker.ts';

const files = new Map([
  ['/command/fix/', 'fix page'],
  ['/command/fix.md', 'fix copy'],
  ['/google123', 'verification'],
  ['/404', 'missing page'],
]);

/** Stands in for Cloudflare's static assets, which redirect a page without its slash. */
const assets = {
  fetch(request: Request) {
    const { pathname } = new URL(request.url);
    if (pathname.endsWith('.html'))
      return Promise.resolve(
        new Response(null, { status: 307, headers: { Location: pathname.slice(0, -'.html'.length) } }),
      );
    if (files.has(`${pathname}/`))
      return Promise.resolve(new Response(null, { status: 307, headers: { Location: `${pathname}/` } }));
    const body = files.get(pathname);
    return Promise.resolve(new Response(body ?? 'not found', { status: body ? 200 : 404 }));
  },
};

const get = (url: string, accept = 'text/html') =>
  worker.fetch(new Request(url, { headers: { Accept: accept } }), { ASSETS: assets });

test('a page comes from the static assets, and its copy when Markdown is preferred', async () => {
  equal(await (await get('https://syncpack.dev/command/fix/')).text(), 'fix page');
  equal(await (await get('https://syncpack.dev/command/fix/', 'text/markdown')).text(), 'fix copy');
});

test('www sends every address to the same one on the apex, for good', async () => {
  const response = await get('https://www.syncpack.dev/command/fix/?q=pin');
  equal(response.status, 301);
  equal(response.headers.get('Location'), 'https://syncpack.dev/command/fix/?q=pin');
});

test('a page without its slash moves to the address with one, for good', async () => {
  const response = await get('https://syncpack.dev/command/fix');
  equal(response.status, 301);
  equal(response.headers.get('Location'), '/command/fix/');
  equal(response.headers.get('X-Content-Type-Options'), 'nosniff');
});

test('a file built as HTML answers at its own name, as search engines check it there', async () => {
  const response = await get('https://syncpack.dev/google123.html');
  equal(response.status, 200);
  equal(await response.text(), 'verification');
});

test('the 404 page says so at its own name too', async () => {
  for (const url of ['https://syncpack.dev/404', 'https://syncpack.dev/404.html']) {
    const response = await get(url);
    equal(response.status, 404, url);
    equal(await response.text(), 'missing page', url);
  }
});
