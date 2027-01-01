import type { DocPage } from '../docs.ts';
import { paths } from '../paths.ts';
import { site } from '../site.ts';

const ending = ` | ${site.name}`;
// Search engines cut off titles which are much longer than this.
export const maxTitleLength = 60;

/** Pages whose heading makes sense on the site, but not in a list of results, or is too long for one. */
const titlesByPath = new Map<string, string>([
  [paths.home, 'Consistent dependency versions in JS monorepos'],
  ['/guide/', 'Guides to keeping monorepo dependencies in step'],
  ['/guide/migrate-v14/', 'Migrate to syncpack 14'],
  ['/guide/migrate-v15/', 'Migrate to syncpack 15'],
  ['/guide/peer-dependencies/', 'Peer dependencies and version groups'],
  ['/guide/whats-new/', 'What’s new in syncpack 15'],
  ['/command/', 'Commands: lint, fix, update, format, list, json'],
  ['/config/', 'Configuration options for .syncpackrc'],
  ['/config/syncpackrc/', 'The .syncpackrc configuration file'],
  ['/version-groups/', 'Version groups: a version policy per dependency'],
  ['/semver-groups/', 'Semver groups: choose the range for each version'],
  ['/update-groups/', 'Update groups: choose which updates to offer'],
  ['/value-groups/', 'Value groups: keep package.json values in step'],
  ['/reference/', 'Reference: dependency types, specifiers and terms'],
  ['/dependency-types/', 'Dependency types which syncpack manages'],
  ['/specifier-types/', 'Specifier types: version formats syncpack reads'],
  ['/glossary/', 'Glossary of syncpack terms'],
  [paths.status, 'Status codes which syncpack gives each dependency'],
  [paths.faq, 'FAQ: versions, banned dependencies and rules'],
  [paths.search, 'Search the syncpack documentation'],
  [`${paths.faq}keep-related-packages-in-step/`, 'How do I keep react and react-dom on the same version?'],
  [`${paths.faq}fix-react-native-version-mismatch/`, 'How do I make packages use my mobile app’s React version?'],
  [`${paths.faq}sync-package-manager-version/`, 'How do I use one packageManager version in every package?'],
  [`${paths.faq}ensure-versions-satisfy-same-range/`, 'How do I check ranges are satisfied by the local version?'],
]);

/** How a reader would search for a page in each section. */
const describers: Partial<Record<string, (title: string) => string>> = {
  command: title => `syncpack ${title} command`,
  config: title => `${title} option in .syncpackrc`,
  'version-groups': title => `${title} version groups`,
  'semver-groups': title => `${title} semver groups`,
  'update-groups': title => `${title} update groups`,
  status: title => `${title} status code`,
};

/**
 * Name a page for someone who sees it in search results, away from the site.
 * `fix` alone doesn't say that it's a syncpack command.
 */
export function getSearchTitle(page: Pick<DocPage, 'path' | 'title' | 'section'>) {
  const name = titlesByPath.get(page.path) ?? describe(page);
  return fits(name + ending) ? name + ending : name;
}

function describe(page: Pick<DocPage, 'title' | 'section'>) {
  const describer = page.section && describers[page.section];
  const longer = describer ? describer(page.title) : page.title;
  return fits(longer + ending) ? longer : page.title;
}

const fits = (title: string) => title.length <= maxTitleLength;
