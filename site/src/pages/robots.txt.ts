import type { APIRoute } from 'astro';

/** Every crawler is welcome, including those which collect training data. */
export const GET: APIRoute = ({ site }) => {
  if (!site) throw new Error('Set `site` in astro.config.mjs');
  return new Response(`User-agent: *
Allow: /

Sitemap: ${new URL('sitemap-index.xml', site).href}
`);
};
