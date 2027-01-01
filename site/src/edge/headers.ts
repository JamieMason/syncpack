/** Google Analytics, which `src/theme/analytics.ts` loads, needs these. */
const analytics = {
  scripts: 'https://*.googletagmanager.com',
  images: 'https://*.google-analytics.com https://*.googletagmanager.com',
  connections: 'https://*.google-analytics.com https://*.analytics.google.com https://*.googletagmanager.com',
};

const contentSecurityPolicy = [
  "default-src 'none'",
  `script-src 'self' 'inline-speculation-rules' ${analytics.scripts}`,
  // Each page carries its own styles, so it needs no second request.
  "style-src 'self' 'unsafe-inline'",
  "font-src 'self'",
  // The arrow on the search filter is a data address.
  `img-src 'self' data: ${analytics.images}`,
  `connect-src 'self' ${analytics.connections}`,
  "form-action 'self'",
  "base-uri 'none'",
  "frame-ancestors 'none'",
].join('; ');

export const pageHeaders = {
  'Content-Security-Policy': contentSecurityPolicy,
  'Cross-Origin-Opener-Policy': 'same-origin',
  'Permissions-Policy': 'camera=(), geolocation=(), microphone=()',
  'Referrer-Policy': 'strict-origin-when-cross-origin',
  'Strict-Transport-Security': 'max-age=31536000',
  'X-Content-Type-Options': 'nosniff',
};
