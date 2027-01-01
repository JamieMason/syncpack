import { toSlug } from '../paths.ts';

/** The size which social networks and chat apps crop the least. */
export const cardSize = { width: 1200, height: 630 };

/** `/command/fix/` has its image at `/og/command/fix.png`. */
export const getCardPath = (pathname: string) => `/og/${toSlug(pathname) || 'index'}.png`;
