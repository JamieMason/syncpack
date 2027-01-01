import { paths } from '../paths.ts';
import type { SectionKey } from '../sections.ts';

interface Sourced {
  sources: string[];
}

/** A page which `src/pages` builds, rather than one written in `content`. */
interface BuiltPage {
  path: string;
  title: string;
  description: string;
  section: SectionKey | undefined;
  isIndex: boolean;
  order: number;
  /** The files its text comes from, given every written page. */
  sources(written: readonly Sourced[]): string[];
}

const everything = (written: readonly Sourced[]) => [...new Set(written.flatMap(page => page.sources))];

export const indexPages = {
  status: {
    path: paths.status,
    title: 'Status codes',
    description:
      'Every status code which syncpack gives to each instance of a dependency and to each package.json file, grouped by what lint and fix do with it.',
    section: 'status',
    isIndex: true,
    order: 0,
    sources: () => ['site/src/pages/status.astro'],
  },
  faq: {
    path: paths.faq,
    title: 'FAQ',
    description:
      'Answers to common questions about keeping dependency versions in step, banning dependencies and enforcing package.json rules with syncpack.',
    section: 'faq',
    isIndex: true,
    order: 0,
    sources: () => ['site/src/pages/faq.astro'],
  },
  search: {
    path: paths.search,
    title: 'Search',
    description: 'Search every command, configuration option, status code and guide in the syncpack documentation.',
    section: undefined,
    isIndex: false,
    order: 0,
    sources: everything,
  },
  agents: {
    path: paths.agents,
    title: 'Use syncpack with AI agents',
    description:
      'Give a coding agent these docs through a skill or plain Markdown, so it writes syncpack configuration which works.',
    section: undefined,
    isIndex: false,
    order: 0,
    sources: () => ['site/src/agents/connect.ts', 'site/src/agents/skill.md'],
  },
} as const satisfies Record<string, BuiltPage>;
