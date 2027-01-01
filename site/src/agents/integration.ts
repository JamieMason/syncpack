import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { AstroIntegration } from 'astro';
import { parse } from 'node-html-parser';
import { paths } from '../paths.ts';
import type { SearchEntry } from '../search/search.ts';
import { sections } from '../sections.ts';
import { site } from '../site.ts';
import { htmlToMarkdown } from './html-to-markdown.ts';

/** A page's Markdown copy, as an agent reads it. */
interface Copy {
  path: string;
  copyPath: string;
  canonical: string;
  lastChanged: string | undefined;
  title: string;
  /** Everything after the title. */
  content: string;
}

/**
 * Write the files for agents which repeat the pages: a Markdown copy of each
 * one, and each section in one file. They come from the finished pages, so
 * they say exactly what the pages say.
 */
export const agentFiles = (): AstroIntegration => ({
  name: 'syncpack-agent-files',
  hooks: {
    'astro:build:done': ({ dir, logger }) => {
      const buildDirectory = fileURLToPath(dir);
      const copies = writeCopies(buildDirectory);
      addDatesToSitemap(buildDirectory, copies);
      const sectionCount = writeFullTexts(buildDirectory, copies);
      logger.info(`Wrote ${copies.length} Markdown copies and ${sectionCount} section files.`);
    },
  },
});

function findPages(buildDirectory: string) {
  return readdirSync(buildDirectory, { recursive: true, encoding: 'utf8' })
    .filter(file => file.endsWith('index.html'))
    .toSorted();
}

function writeCopies(buildDirectory: string): Copy[] {
  return findPages(buildDirectory).flatMap(file => {
    const copy = readCopy(readFileSync(join(buildDirectory, file), 'utf8'), file);
    if (!copy) return [];
    const target = join(buildDirectory, copy.copyPath);
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, writeCopy(copy));
    return [copy];
  });
}

export function readCopy(html: string, file = 'A page'): Copy | undefined {
  const root = parse(html);
  const read = (selector: string, name: string) => root.querySelector(selector)?.getAttribute(name);
  const copyPath = read('link[rel="alternate"][type="text/markdown"]', 'href');
  // The 404 page has no copy.
  if (!copyPath) return undefined;
  const canonical = read('link[rel="canonical"]', 'href');
  const main = root.querySelector('main');
  if (!(canonical && main)) throw new Error(`${file} has no canonical or main`);
  const url = new URL(canonical);
  const { title, description, markdown } = htmlToMarkdown(main.innerHTML, url);
  return {
    path: url.pathname,
    copyPath,
    canonical,
    lastChanged: read('meta[property="article:modified_time"]', 'content'),
    title,
    content: [description, markdown].filter(Boolean).join('\n\n'),
  };
}

/** A copy read on its own says where it came from in front matter. */
export const writeCopy = (copy: Copy) =>
  [
    '---',
    `url: ${copy.canonical}`,
    ...(copy.lastChanged ? [`last_updated: ${copy.lastChanged}`] : []),
    '---',
    '',
    `# ${copy.title}`,
    '',
    copy.content,
    '',
  ].join('\n');

/** Front matter only works at the top of a file, so a joined copy lists its address under its title. */
const writeJoinedCopy = (copy: Copy, origin: string) =>
  [
    `# ${copy.title}`,
    '',
    `- URL: ${copy.canonical}`,
    `- Markdown: ${origin}${copy.copyPath}`,
    ...(copy.lastChanged ? [`- Last updated: ${copy.lastChanged}`] : []),
    '',
    copy.content,
    '',
  ].join('\n');

export const joinCopies = (label: string, copies: readonly Copy[]) =>
  [
    `# ${site.name}: ${label}\n\nEvery page in this section, in one file. Each page starts with its title and address.\n`,
    ...copies.map(copy => writeJoinedCopy(copy, new URL(copy.canonical).origin)),
  ].join('\n');

/** Tell search engines when each page last changed, as the page itself does. */
function addDatesToSitemap(buildDirectory: string, copies: readonly Copy[]) {
  const file = join(buildDirectory, 'sitemap-0.xml');
  writeFileSync(file, addDates(readFileSync(file, 'utf8'), copies));
}

export function addDates(xml: string, copies: readonly Copy[]) {
  const datesByPath = new Map(copies.map(copy => [copy.path, copy.lastChanged]));
  return xml.replace(/<loc>([^<]*)<\/loc>/g, (loc, address: string) => {
    const date = datesByPath.get(new URL(address).pathname);
    return date ? `${loc}<lastmod>${date}</lastmod>` : loc;
  });
}

/** Every page of each section in one file, and a list of those files. */
function writeFullTexts(buildDirectory: string, copies: readonly Copy[]) {
  const entries: SearchEntry[] = JSON.parse(readFileSync(join(buildDirectory, paths.searchIndex), 'utf8'));
  const copiesByPath = new Map(copies.map(copy => [copy.path, copy]));
  const origin = new URL(copies[0]?.canonical ?? '').origin;
  const files = Object.values(sections).flatMap(({ label, path }) => {
    const members = entries
      .filter(entry => entry.section === label)
      .flatMap(entry => copiesByPath.get(entry.path) ?? []);
    if (members.length === 0) return [];
    const text = joinCopies(label, members);
    const filePath = paths.fullText(path);
    writeFileSync(join(buildDirectory, filePath), text);
    return [describeFullText(label, `${origin}${filePath}`, members.length, text)];
  });
  writeFileSync(
    join(buildDirectory, paths.llmsFull),
    `# ${site.name}: complete documentation

> Each file holds every page of one section, as Markdown. Load only the ones you need. To find single pages, use [llms.txt](${origin}${paths.llms}).

${files.join('\n')}
`,
  );
  return files.length;
}

export function describeFullText(label: string, address: string, pageCount: number, text: string) {
  const size = Math.ceil(Buffer.byteLength(text) / 1024);
  return `- [${label}](${address}): ${pageCount} ${pageCount === 1 ? 'page' : 'pages'}, ${size} KB`;
}
