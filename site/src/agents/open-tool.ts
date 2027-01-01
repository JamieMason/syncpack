import { type Library, loadPage } from './library.ts';
import { readText, type Tool } from './tool.ts';

export const createOpenTool = (library: Library, location: Pick<Location, 'pathname' | 'hash' | 'assign'>): Tool => ({
  name: 'open_page',
  title: 'Open a documentation page',
  description:
    'Takes the person to a page of the syncpack documentation in this tab, so they can see it. A link to a heading, such as "/glossary/#key", opens at that heading. The same tools are ready on the new page.',
  inputSchema: {
    type: 'object',
    properties: {
      page: {
        type: 'string',
        description: 'A path from search_docs, a link, or a name such as "DiffersToPin".',
      },
    },
    required: ['page'],
  },
  annotations: { readOnlyHint: false },
  async execute(input, options) {
    const reference = readText(input.page);
    if (!reference) return 'Say which page to open.';
    const page = await loadPage(library, reference, options?.signal);
    if (options?.signal?.aborted) return 'Cancelled. No page was opened.';
    if ('problem' in page) return page.problem;
    const address = `${page.path}${page.hash}`;
    if (page.path === location.pathname && page.hash === location.hash) return `${address} is already open.`;
    location.assign(address);
    return `Opening ${address}`;
  },
});
