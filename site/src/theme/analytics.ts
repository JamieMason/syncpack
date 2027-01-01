/** Google Analytics. The security policy in `src/edge/headers.ts` allows it. */
const analyticsId = 'G-DXPH5LLJ0N';

type Gtag = (...args: unknown[]) => void;

/**
 * Count the visit with Google Analytics. This runs after the page has
 * appeared, so the tag never delays it.
 */
export function startAnalytics() {
  const page = window as typeof window & { dataLayer?: unknown[]; gtag?: Gtag };
  page.dataLayer ??= [];
  // The tag reads each call as an `arguments` object, not as an array.
  page.gtag = function gtag() {
    // biome-ignore lint/complexity/noArguments: the tag expects them
    page.dataLayer?.push(arguments);
  };
  page.gtag('js', new Date());
  page.gtag('config', analyticsId);
  const tag = document.createElement('script');
  tag.async = true;
  tag.src = `https://www.googletagmanager.com/gtag/js?id=${analyticsId}`;
  document.head.append(tag);
}
