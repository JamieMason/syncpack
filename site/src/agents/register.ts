import { loadEntries } from '../search/load.ts';
import type { Tool } from './tool.ts';
import { createPageTools } from './tools.ts';

export interface ModelContext {
  registerTool(tool: Tool, options: { signal: AbortSignal }): Promise<void> | void;
  /** From Chrome 160, agents wait for this before they read the tools. */
  waitForToolsUntil?(ready: Promise<unknown>): void;
}

const createTools = () =>
  createPageTools(
    {
      origin: location.origin,
      fetch: (path, options) => fetch(path, options),
      loadEntries,
    },
    location,
  );

/** Offer every tool, or none of them if one is refused. */
export async function registerTools(modelContext: ModelContext, tools: readonly Tool[] = createTools()) {
  const registration = new AbortController();
  try {
    for (const tool of tools) await modelContext.registerTool(tool, { signal: registration.signal });
  } catch (error) {
    registration.abort();
    throw error;
  }
}
