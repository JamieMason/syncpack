import type { SearchAnswer } from './search-docs.ts';

/** A tool in the shape which WebMCP uses. */
export interface Tool {
  name: string;
  title: string;
  description: string;
  inputSchema: { type: 'object'; [keyword: string]: unknown };
  outputSchema?: { type: 'object'; [keyword: string]: unknown };
  annotations: { readOnlyHint: boolean };
  execute(input: Record<string, unknown>, options?: { signal?: AbortSignal }): Promise<string | SearchAnswer>;
}

export const readText = (value: unknown) => (typeof value === 'string' ? value.trim() : '');
