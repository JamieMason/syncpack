const partialImport = /from\s+["']@partials\/([^"']+)["']/g;

/**
 * Find every partial a page imports, and every file those partials import in
 * turn, each once, given how to read a partial.
 */
export function findPartials(text: string, read: (file: string) => string): string[] {
  const found = new Set<string>();
  const visit = (source: string) => {
    for (const [, file = ''] of source.matchAll(partialImport)) {
      if (found.has(file)) continue;
      found.add(file);
      visit(read(file));
    }
  };
  visit(text);
  return [...found];
}
