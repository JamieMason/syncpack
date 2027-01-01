import type { Library } from './library.ts';
import { createOpenTool } from './open-tool.ts';
import { createReadTool } from './read-tool.ts';
import { createSearchTool } from './search-tool.ts';
import type { Tool } from './tool.ts';

// Chrome hides the message of a thrown error, so a tool returns its advice.

/** The tools which a page offers to an agent in the browser. */
export const createPageTools = (
  library: Library,
  location: Pick<Location, 'pathname' | 'search' | 'hash' | 'assign'>,
): Tool[] => [createSearchTool(library), createReadTool(library, location), createOpenTool(library, location)];
