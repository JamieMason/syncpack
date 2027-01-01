import { type CollectionEntry, getCollection } from 'astro:content';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { findMissingGrouping } from './page/grouping.ts';
import { indexPages } from './page/index-pages.ts';
import { findPartials } from './page/sources.ts';
import { paths } from './paths.ts';
import { type FaqTopic, type SectionKey, type StatusKind, isSectionKey, sections } from './sections.ts';

/** One page of the site, as every menu, list and file for agents sees it. */
export interface DocPage {
  /** Such as `/command/fix/`. */
  path: string;
  title: string;
  /** One or two sentences, which may hold inline Markdown. */
  description: string;
  /** The home page belongs to no section. */
  section: SectionKey | undefined;
  /** The page which introduces its section. */
  isIndex: boolean;
  order: number;
  status: StatusKind | undefined;
  topic: FaqTopic | undefined;
  /** Such as `New`, shown beside its link in the menu. */
  badge: string | undefined;
  /** The files its text comes from, from the root of the repository. */
  sources: string[];
}

type Entry = CollectionEntry<'docs'> | CollectionEntry<'faq'>;

const siteFolder = 'site';
const docsFolder = 'src/content/docs/';
const partialsFolder = 'src/_partials';

let loading: Promise<DocPage[]> | undefined;

/** Every page, in the order the menus list them. */
export function getDocPages(): Promise<DocPage[]> {
  loading ??= loadDocPages();
  return loading;
}

async function loadDocPages(): Promise<DocPage[]> {
  const docs = await getCollection('docs', ({ id }) => id !== '404');
  const faqs = await getCollection('faq');
  const written = [...docs.map(entry => readDocsEntry(entry)), ...faqs.map(entry => readFaqEntry(entry))];
  const built = Object.values(indexPages).map(page => ({
    ...page,
    status: undefined,
    topic: undefined,
    badge: undefined,
    sources: page.sources(written),
  }));
  const pages = [...written, ...built].map(page =>
    page.isIndex ? { ...page, sources: withMembers(page, written) } : page,
  );
  return pages.toSorted((a, b) => a.order - b.order || a.title.localeCompare(b.title, 'en', { sensitivity: 'base' }));
}

function readDocsEntry(entry: CollectionEntry<'docs'>): DocPage {
  const file = requireFilePath(entry);
  const [folder = ''] = file.slice(docsFolder.length).split(/[/.]/);
  const section = isSectionKey(folder) ? folder : undefined;
  const path = entry.id === 'index' ? paths.home : `/${entry.id}/`;
  return requireGrouping(file, {
    ...readCommon(entry),
    path,
    section,
    isIndex: section !== undefined && sections[section].path === path,
  });
}

function readFaqEntry(entry: CollectionEntry<'faq'>): DocPage {
  return requireGrouping(requireFilePath(entry), {
    ...readCommon(entry),
    path: `${paths.faq}${entry.id}/`,
    section: 'faq',
    isIndex: false,
  });
}

/** The schema can't tell which pages need these fields, as it never sees where a page is. */
function requireGrouping(file: string, page: DocPage) {
  const missing = findMissingGrouping(page);
  if (missing) throw new Error(`${file} needs a \`${missing}\` in its frontmatter`);
  return page;
}

function readCommon(entry: Entry) {
  const { title, description, sidebar, status, topic } = entry.data;
  if (!description) throw new Error(`${entry.filePath} needs a description`);
  return {
    title,
    description,
    order: sidebar.order ?? Number.MAX_SAFE_INTEGER,
    status,
    topic,
    badge: readBadge(sidebar.badge),
    sources: readSources(entry),
  };
}

function readBadge(badge: unknown) {
  if (typeof badge === 'string') return badge;
  if (badge && typeof badge === 'object' && 'text' in badge) return String(badge.text);
  return undefined;
}

function requireFilePath(entry: Entry) {
  if (!entry.filePath) throw new Error(`${entry.id} has no source file`);
  return entry.filePath;
}

/** A page changes when its own file, or any partial it imports however deeply, changes. */
function readSources(entry: Entry) {
  const partials = findPartials(entry.body ?? '', readPartial).map(file => `${siteFolder}/${partialsFolder}/${file}`);
  return [`${siteFolder}/${requireFilePath(entry)}`, ...partials];
}

// Astro builds from the site's folder.
const readPartial = (file: string) => readFileSync(join(process.cwd(), partialsFolder, file), 'utf8');

/** A list changes with the pages it describes. */
function withMembers(index: DocPage, pages: readonly DocPage[]) {
  const members = pages.filter(page => page.section === index.section && page !== index);
  return [...new Set([...index.sources, ...members.flatMap(page => page.sources)])];
}
