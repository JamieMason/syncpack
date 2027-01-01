import type { DocPage } from '../docs.ts';
import { paths } from '../paths.ts';
import { site } from '../site.ts';
import { stripMarkdown } from '../text.ts';
import type { Crumb } from './trail.ts';

export interface PageFacts {
  page: DocPage;
  /** Plain text, as search results show it. */
  description: string;
  lastChanged: string | undefined;
  trail: readonly Crumb[];
  /** The pages a section's own page lists. */
  members: readonly DocPage[];
  /** Turn a path into the full address which search engines expect. */
  toUrl: (path: string) => string;
}

type Thing = Record<string, unknown> & { '@type': string };

/** Describe a page in schema.org terms, using only facts the page shows. */
export function getStructuredData(facts: PageFacts) {
  const software = describeSoftware(facts);
  const graph: Thing[] = [describePage(facts, { '@id': software['@id'] }), software];
  if (facts.trail.length > 0) graph.push(describeTrail(facts));
  graph.push(describeSite(facts));
  return { '@context': 'https://schema.org', '@graph': graph };
}

/** The FAQ page marks up its questions in place, under this name. */
export const getPageId = (url: string) => `${url}#page`;

type Reference = { '@id': unknown };

function describePage(facts: PageFacts, about: Reference): Thing {
  const { page, description, lastChanged, toUrl } = facts;
  const url = toUrl(page.path);
  const common = {
    '@id': getPageId(url),
    url,
    name: page.title,
    description,
    inLanguage: site.language,
    ...(lastChanged && { dateModified: lastChanged }),
    author: { '@id': toUrl('/#author') },
    isPartOf: { '@id': toUrl('/#website') },
  };
  if (page.path === paths.home) return { '@type': 'WebPage', ...common, mainEntity: about };
  // Each question and its answer are Microdata in the page itself.
  if (page.path === paths.faq) return { '@type': 'FAQPage', ...common, about };
  // `/value-groups/` introduces its section but lists nothing, so it's an article.
  if (page.isIndex && facts.members.length > 0)
    return {
      '@type': 'CollectionPage',
      ...common,
      about,
      mainEntity: listPages(facts.members, toUrl),
    };
  if (page.path === paths.search) return { '@type': 'SearchResultsPage', ...common, about };
  return { '@type': 'TechArticle', ...common, headline: page.title, about };
}

function listPages(pages: readonly DocPage[], toUrl: PageFacts['toUrl']): Thing {
  return {
    '@type': 'ItemList',
    numberOfItems: pages.length,
    itemListElement: pages.map(({ title, path }, index) => ({
      '@type': 'ListItem',
      position: index + 1,
      name: stripMarkdown(title),
      url: toUrl(path),
    })),
  };
}

function describeTrail({ trail, toUrl }: PageFacts): Thing {
  return {
    '@type': 'BreadcrumbList',
    itemListElement: trail.map(({ name, path }, index) => ({
      '@type': 'ListItem',
      position: index + 1,
      name,
      item: toUrl(path),
    })),
  };
}

function describeSoftware({ toUrl }: PageFacts): Thing {
  return {
    '@type': 'SoftwareSourceCode',
    '@id': toUrl('/#software'),
    name: site.name,
    description: site.description,
    url: toUrl('/'),
    version: site.version,
    sameAs: site.package,
    codeRepository: site.repository,
    programmingLanguage: 'Rust',
    runtimePlatform: 'Node.js',
    license: 'https://spdx.org/licenses/MIT.html',
    author: {
      '@type': 'Person',
      '@id': toUrl('/#author'),
      name: site.author.name,
      url: site.author.url,
      image: site.author.image,
      sameAs: site.author.sameAs,
    },
  };
}

function describeSite({ toUrl }: PageFacts): Thing {
  return {
    '@type': 'WebSite',
    '@id': toUrl('/#website'),
    url: toUrl('/'),
    name: site.name,
    alternateName: 'syncpack',
    inLanguage: site.language,
    potentialAction: {
      '@type': 'SearchAction',
      target: {
        '@type': 'EntryPoint',
        urlTemplate: `${toUrl(paths.search)}?q={query}`,
      },
      'query-input': 'required name=query',
    },
  };
}
