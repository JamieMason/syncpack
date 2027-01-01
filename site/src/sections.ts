/**
 * The parts of the site, in the order the menus show them. A page belongs to
 * the folder it sits in under `content/docs`, whatever its address.
 */
export const sections = {
  guide: { label: 'Guides', path: '/guide/' },
  command: { label: 'Commands', path: '/command/' },
  config: { label: 'Configuration file', path: '/config/' },
  'version-groups': { label: 'Version groups', path: '/version-groups/' },
  'semver-groups': { label: 'Semver groups', path: '/semver-groups/' },
  'update-groups': { label: 'Update groups', path: '/update-groups/' },
  'value-groups': { label: 'Value groups', path: '/value-groups/' },
  reference: { label: 'Reference', path: '/reference/' },
  status: { label: 'Status codes', path: '/status/' },
  faq: { label: 'FAQ', path: '/faq/' },
} as const;

export type SectionKey = keyof typeof sections;

export const isSectionKey = (key: string): key is SectionKey => Object.hasOwn(sections, key);

/** Each group is also a property of the configuration file. */
export const groupConfigKeys = {
  'version-groups': 'versionGroups',
  'semver-groups': 'semverGroups',
  'update-groups': 'updateGroups',
  'value-groups': 'valueGroups',
} as const satisfies Partial<Record<SectionKey, string>>;

/** What `lint` and `fix` make of an instance with a status of each kind. */
export const statusKinds = {
  valid: 'Valid',
  fixable: 'Fixable',
  unfixable: 'Unfixable',
  suspect: 'Suspect',
  conflict: 'Conflict',
  format: 'Format',
} as const;

export type StatusKind = keyof typeof statusKinds;

/** The questions on the FAQ page, by what they are about. */
export const faqTopics = {
  versions: 'Keeping versions in step',
  banned: 'Banned and misplaced dependencies',
  'package-json': 'package.json rules',
} as const;

export type FaqTopic = keyof typeof faqTopics;
