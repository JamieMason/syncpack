import { serve } from './serve.ts';

interface Environment {
  /** The built site. Cloudflare supplies it from `wrangler.jsonc`. */
  ASSETS: { fetch(request: Request): Promise<Response> };
}

/** Every request, so that headers can depend on the status of the file. */
export default {
  fetch(request: Request, { ASSETS }: Environment): Promise<Response> {
    const url = new URL(request.url);
    if (url.hostname.startsWith('www.')) return Promise.resolve(toApex(url));
    return serve(request, {
      next: async () => {
        if (isNotFoundPage(url.pathname))
          // Without the request's conditions, so the page comes back whole.
          return toNotFound(await ASSETS.fetch(new Request(new URL(notFoundPage, url), { method: request.method })));
        const asset = await ASSETS.fetch(request);
        if (isHtmlFileRedirect(asset, url))
          return ASSETS.fetch(new Request(new URL(trimHtml(url.pathname), url), request));
        return makePermanent(asset);
      },
      fetch: copy => ASSETS.fetch(new Request(copy, request)),
    });
  },
};

function toApex(url: URL) {
  url.hostname = url.hostname.slice('www.'.length);
  return Response.redirect(url.href, 301);
}

const notFoundPage = '/404';

/** Cloudflare serves the 404 page at its own name as a page which exists. */
const isNotFoundPage = (pathname: string) => pathname === notFoundPage || pathname === `${notFoundPage}.html`;

const toNotFound = (page: Response) => new Response(page.body, { status: 404, headers: page.headers });

const trimHtml = (pathname: string) => pathname.slice(0, -'.html'.length);

/**
 * Cloudflare moves `/file.html` to `/file`. Search engines check their
 * verification files at the name they gave them, so serve it there.
 */
function isHtmlFileRedirect(asset: Response, url: URL) {
  if (asset.status !== 307 || !url.pathname.endsWith('.html')) return false;
  return asset.headers.get('Location') === trimHtml(url.pathname);
}

/**
 * Cloudflare adds the slash to a page's address with a temporary redirect.
 * The slash is how the page will always be addressed, so say so.
 */
function makePermanent(asset: Response) {
  if (asset.status !== 307) return asset;
  return new Response(asset.body, { status: 301, headers: asset.headers });
}
