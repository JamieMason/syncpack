# Documentation site

The site uses [Astro](https://astro.build) and [Starlight](https://starlight.astro.build)
with its own design. Pages are MDX files in `src/content/docs`, and answers to
common questions are in `src/faq`.

Run these from this folder.

| Command | What it does |
| --- | --- |
| `pnpm install` | Install the site's dependencies |
| `pnpm run dev` | Serve the site at `http://localhost:4321` |
| `pnpm run build` | Check types, build `dist/`, then check links, routes and metadata |
| `pnpm run preview` | Serve `dist/` at `http://localhost:4321` |
| `pnpm test` | Test search, the Markdown copies, the agent tools |
| `node scripts/make-icons.ts` | Redraw the icons after changing the logo |

Set `SITE_URL` to the public address when building anywhere but
`https://syncpack.dev`. Canonical addresses, the sitemap, social images and
every file for agents use it.

Each page shows when its sources last changed in git, so the build needs the
full history. It stops if the clone is shallow.

## Writing pages

- Every page needs a `description` in its frontmatter. It is the lead under the
  title, the search result text and the summary agents see.
- A status page needs `status`, and a question in `src/faq` needs `topic`. The
  values are in `src/sections.ts`, and the build stops if one is missing.
- Link to other pages with the aliases in `remark-plugins/link-aliases.mjs`,
  such as `[fix](COMMAND_FIX)`.
- Code blocks are labelled with the heading above them. Give a block a
  `title="file name"` to show the file it belongs in.
- Use `Badge`, `Aside`, `Tabs`, `TabItem` and `Code` from `@components`.

## Where things are

| Folder | What it holds |
| --- | --- |
| `src/content/docs` | The pages, in a folder for each section |
| `src/faq` | Answers to common questions, one file each |
| `src/_partials` | Text which several pages share, such as command options |
| `src/pages` | Pages which are built from others: status codes, FAQ, search and agents |
| `src/theme` | The parts of a page |
| `src/components` | The components which MDX pages use |
| `src/page` | Titles, dates, breadcrumbs and structured data |
| `src/menus` | The menu beside each page |
| `src/search` | The search index and its ranking |
| `src/agents` | Markdown copies, llms.txt, the agent tools, the skill and how to connect |
| `src/social` | The image shown when a page is shared, drawn for each page |
| `src/edge` | Security headers, and Markdown for clients which ask for it |

`src/agents/register.ts` offers the tools to an agent in the browser, through
WebMCP.
