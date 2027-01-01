import type { Library } from './library.ts';
import { searchDocs, sectionNames } from './search-docs.ts';
import type { Tool } from './tool.ts';

export const createSearchTool = ({ loadEntries }: Library): Tool => ({
  name: 'search_docs',
  title: 'Search the documentation',
  description:
    'Finds pages in the syncpack documentation from a name or a question: commands, properties of .syncpackrc, kinds of version group, status codes, guides and answers to common questions. A status code such as "DiffersToPin" or "differs to pin" finds its own page first.',
  inputSchema: {
    type: 'object',
    properties: {
      query: {
        type: 'string',
        description: 'A name or what you want to do, such as "SameRangeMismatch" or "ban a dependency in one package".',
      },
      section: {
        type: 'string',
        enum: sectionNames,
        description: 'Keep only pages in this section.',
      },
      page_number: {
        type: 'integer',
        minimum: 1,
        description: 'Use next_page from the last answer to see more results.',
      },
    },
  },
  outputSchema: {
    type: 'object',
    properties: {
      total: { type: 'integer' },
      results: {
        type: 'array',
        items: {
          type: 'object',
          properties: {
            title: { type: 'string' },
            path: { type: 'string', description: 'Pass to read_page.' },
            section: { type: 'string' },
            summary: { type: 'string' },
          },
          required: ['title', 'path'],
        },
      },
      next_page: { type: 'integer' },
      advice: { type: 'string' },
    },
    required: ['total', 'results'],
  },
  annotations: { readOnlyHint: true },
  execute: async input => searchDocs(input, loadEntries),
});
