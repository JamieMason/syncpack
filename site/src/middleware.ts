import { fontData } from 'astro:assets';
import { defineMiddleware } from 'astro:middleware';
import { sortHead } from './page/head-order.ts';
import { prioritiseRequests } from './page/loading.ts';

const codeFontUrl = getFontUrl('--font-geist-mono');

export const onRequest = defineMiddleware(async (_context, next) => {
  const response = await next();
  const isPage = response.headers.get('content-type')?.startsWith('text/html');
  if (!isPage) return response;
  const html = prioritiseRequests(await response.text(), codeFontUrl);
  return new Response(sortHead(html), response);
});

function getFontUrl(cssVariable: keyof typeof fontData) {
  const url = fontData[cssVariable]?.[0]?.src[0]?.url;
  if (!url) throw new Error(`No font file for ${cssVariable}`);
  return url;
}
