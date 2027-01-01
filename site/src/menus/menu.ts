import type { DocPage } from '../docs.ts';
import { indexPages } from '../page/index-pages.ts';
import { paths } from '../paths.ts';
import { type SectionKey, faqTopics, groupConfigKeys, sections, statusKinds } from '../sections.ts';

export interface MenuLink {
  label: string;
  path: string;
  /** Such as `New`. */
  badge?: string | undefined;
}

export interface MenuSection {
  heading?: MenuLink | string;
  links: MenuLink[];
  /** Commands, options and status codes are set like code. */
  isCode?: boolean;
}

export interface MenuGroup {
  label: string;
  links: MenuLink[];
  isCode: boolean;
}

export interface Menu {
  label: string;
  up?: MenuLink;
  heading?: MenuLink;
  sections: MenuSection[];
  /** Collapsible groups, for lists too long to show at once. */
  groups: MenuGroup[];
}

const toLink = ({ title, path, badge }: DocPage): MenuLink => ({
  label: title,
  path,
  badge,
});

const sectionLink = (key: SectionKey): MenuLink => ({
  label: sections[key].label,
  path: sections[key].path,
});

const allDocs: MenuLink = { label: 'All docs', path: paths.home };

/** Show the pages nearest to this one, instead of every page on the site. */
export function getMenu(pathname: string, pages: readonly DocPage[]): Menu {
  const page = pages.find(({ path }) => path === pathname);
  const inSection = (key: SectionKey) => pages.filter(member => member.section === key && !member.isIndex);
  switch (page?.section) {
    case 'status':
      return getStatusMenu(inSection('status'));
    case 'faq':
      return getFaqMenu(inSection('faq'));
    case 'command':
      return getListMenu('command', inSection('command'), allDocs);
    case 'config':
    case 'value-groups':
      return getConfigMenu(inSection('config'));
    case 'version-groups':
    case 'semver-groups':
    case 'update-groups':
      return getListMenu(page.section, inSection(page.section), sectionLink('config'));
    default:
      return getMainMenu(pages);
  }
}

function getMainMenu(pages: readonly DocPage[]): Menu {
  const find = (path: string) => pages.find(page => page.path === path);
  const links = (...found: (DocPage | undefined)[]) => found.flatMap(page => (page ? [toLink(page)] : []));
  const whatsNew = find('/guide/whats-new/');
  const guides = pages.filter(
    page => page.section === 'guide' && !page.isIndex && page.path !== paths.home && page !== whatsNew,
  );
  const commands = pages.filter(page => page.section === 'command' && !page.isIndex);
  const reference = pages.filter(page => page.section === 'reference' && !page.isIndex);
  return {
    label: 'Documentation',
    sections: [
      {
        heading: 'Start here',
        links: [
          { label: 'Getting started', path: paths.home },
          ...links(whatsNew),
          sectionLink('faq'),
          { label: 'AI agents', path: indexPages.agents.path },
          { label: 'Search', path: paths.search },
        ],
      },
      {
        heading: sectionLink('command'),
        links: commands.map(toLink),
        isCode: true,
      },
      {
        heading: sectionLink('config'),
        links: [
          sectionLink('version-groups'),
          sectionLink('semver-groups'),
          sectionLink('update-groups'),
          sectionLink('value-groups'),
        ],
      },
      {
        heading: sectionLink('reference'),
        links: [sectionLink('status'), ...reference.map(toLink)],
      },
      { heading: sectionLink('guide'), links: guides.map(toLink) },
    ],
    groups: [],
  };
}

function getListMenu(key: SectionKey, members: readonly DocPage[], up: MenuLink): Menu {
  return {
    label: sections[key].label,
    up,
    heading: sectionLink(key),
    sections: [{ links: members.map(toLink), isCode: key === 'command' }],
    groups: [],
  };
}

/** Each group is also a property, so it sits among the other properties. */
function getConfigMenu(members: readonly DocPage[]): Menu {
  const [first, ...rest] = members.map(toLink);
  const groups = Object.entries(groupConfigKeys).map(([key, label]) => ({
    label,
    path: sections[key as keyof typeof groupConfigKeys].path,
  }));
  const byLabel = (a: MenuLink, b: MenuLink) => a.label.localeCompare(b.label, 'en', { sensitivity: 'base' });
  return {
    label: sections.config.label,
    up: allDocs,
    heading: sectionLink('config'),
    sections: [
      {
        links: [...(first ? [first] : []), ...[...rest, ...groups].sort(byLabel)],
        isCode: true,
      },
    ],
    groups: [],
  };
}

function getStatusMenu(members: readonly DocPage[]): Menu {
  return {
    label: sections.status.label,
    up: sectionLink('reference'),
    heading: sectionLink('status'),
    sections: [],
    groups: Object.entries(statusKinds).flatMap(([kind, label]) => {
      const links = members.filter(page => page.status === kind).map(toLink);
      return links.length > 0 ? [{ label, links, isCode: true }] : [];
    }),
  };
}

function getFaqMenu(members: readonly DocPage[]): Menu {
  return {
    label: sections.faq.label,
    up: allDocs,
    heading: sectionLink('faq'),
    sections: Object.entries(faqTopics).map(([topic, heading]) => ({
      heading,
      links: members.filter(page => page.topic === topic).map(toLink),
    })),
    groups: [],
  };
}
