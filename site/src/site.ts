import manifest from '../../package.json' with { type: 'json' };

/** Facts about the site itself, shared by pages, metadata and agent files. */
export const site = {
  name: 'Syncpack',
  description:
    'Consistent dependency versions in large JavaScript monorepos. Syncpack finds mismatched versions, fixes them to match your rules, updates them from the registry and formats package.json files.',
  version: manifest.version,
  package: 'https://www.npmjs.com/package/syncpack',
  repository: 'https://github.com/JamieMason/syncpack',
  sponsor: 'https://github.com/sponsors/JamieMason',
  bluesky: 'https://bsky.app/profile/foldleft.bsky.social',
  author: {
    name: 'Jamie Mason',
    url: 'https://github.com/JamieMason',
    image: 'https://avatars.githubusercontent.com/u/320492?v=4',
    sameAs: [
      'https://github.com/JamieMason',
      'https://bsky.app/profile/foldleft.bsky.social',
      'http://uk.linkedin.com/in/jamiemasonleeds',
      'https://twitter.com/fold_left',
    ],
  },
  language: 'en-GB',
} as const;

/** Give the public address, which full links need. */
export function requireSite(address: URL | undefined) {
  if (!address) throw new Error('Set `site` in astro.config.mjs');
  return address;
}
