// @ts-check
import { unified } from '@astrojs/markdown-remark';
import sitemap from '@astrojs/sitemap';
import starlight from '@astrojs/starlight';
import { defineConfig, fontProviders } from 'astro/config';
import rehypeExternalLinks from 'rehype-external-links';
import { linkAliases } from './remark-plugins/link-aliases.mjs';
import { agentFiles } from './src/agents/integration.ts';
import { labelCode } from './src/code/label-code.ts';
import { highlighting } from './src/code/theme.ts';
import { headingIds } from './src/markdown/heading-ids.ts';
import { publicOrigin } from './src/origin.ts';
import { paths } from './src/paths.ts';
import { site } from './src/site.ts';

/** @param {string} name */
const theme = name => `./src/theme/${name}.astro`;

// Starlight remembers which groups are open in its own sidebar. Ours always
// opens the current one, and the script can't be turned off by a setting.
const removeUnusedSidebarScript = {
  name: 'syncpack-remove-unused-sidebar-script',
  enforce: /** @type {const} */ ('pre'),
  /** @param {string} id */
  load: id => (id.includes('SidebarPersistState') ? '' : undefined),
};

// https://astro.build/config
export default defineConfig({
  // Canonical addresses, the sitemap and link previews all start with this.
  site: process.env.SITE_URL ?? publicOrigin,
  trailingSlash: 'always',
  // Speculation rules in the page's head do this without a script.
  prefetch: false,
  build: { inlineStylesheets: 'always' },
  vite: {
    plugins: [removeUnusedSidebarScript],
    build: { cssMinify: true, sourcemap: false },
  },
  markdown: {
    shikiConfig: highlighting,
    processor: unified({
      smartypants: false,
      remarkPlugins: [linkAliases, labelCode],
      rehypePlugins: [headingIds, [rehypeExternalLinks, { rel: ['nofollow', 'noopener'] }]],
    }),
  },
  fonts: [
    {
      provider: fontProviders.local(),
      name: 'Geist',
      cssVariable: '--font-geist',
      fallbacks: ['system-ui', 'sans-serif'],
      options: {
        variants: [
          {
            src: ['./src/fonts/geist.woff2'],
            weight: '100 900',
            style: 'normal',
          },
        ],
      },
    },
    {
      provider: fontProviders.local(),
      name: 'Geist Mono',
      cssVariable: '--font-geist-mono',
      fallbacks: ['ui-monospace', 'monospace'],
      options: {
        variants: [
          {
            src: ['./src/fonts/geist-mono.woff2'],
            weight: '100 900',
            style: 'normal',
          },
        ],
      },
    },
  ],
  integrations: [
    // `agentFiles` adds the date each page last changed, once pages exist.
    sitemap(),
    starlight({
      title: site.name,
      // Search engines want a bitmap, and iOS wants its own size.
      head: [
        {
          tag: 'link',
          attrs: {
            rel: 'icon',
            href: '/favicon-96.png',
            sizes: '96x96',
            type: 'image/png',
          },
        },
        {
          tag: 'link',
          attrs: { rel: 'apple-touch-icon', href: '/apple-touch-icon.png' },
        },
        {
          tag: 'link',
          attrs: {
            rel: 'search',
            type: 'application/opensearchdescription+xml',
            title: site.name,
            href: paths.openSearch,
          },
        },
      ],
      customCss: ['./src/styles/theme.css'],
      expressiveCode: false,
      pagefind: false,
      tableOfContents: false,
      markdown: { headingLinks: false },
      routeMiddleware: './src/page/metadata.ts',
      components: {
        Banner: theme('Nothing'),
        ContentPanel: theme('Slot'),
        DraftContentNotice: theme('Nothing'),
        FallbackContentNotice: theme('Nothing'),
        Footer: theme('Nothing'),
        Head: theme('Head'),
        Header: theme('Header'),
        Hero: theme('Nothing'),
        MarkdownContent: theme('MarkdownContent'),
        PageFrame: theme('PageFrame'),
        PageSidebar: theme('PageSidebar'),
        PageTitle: theme('PageTitle'),
        Sidebar: theme('Sidebar'),
        SkipLink: theme('SkipLink'),
        ThemeProvider: theme('Nothing'),
        TwoColumnContent: theme('TwoColumnContent'),
      },
    }),
    agentFiles(),
  ],
});
