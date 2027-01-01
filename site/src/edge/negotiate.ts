/** Browsers never name Markdown, so only a client which asks for it gets it. */
export function prefersMarkdown(accept: string | null) {
  const ranges = parseAccept(accept ?? '');
  const markdown = getQuality(ranges, ['text/markdown']);
  // A wildcard covers HTML, so `*/*` alone still means a browser.
  const html = getQuality(ranges, ['text/html', 'text/*', '*/*']);
  return markdown > 0 && markdown >= html;
}

interface MediaRange {
  name: string;
  quality: number;
}

/** How much a client wants each range it names, from 0 to 1. */
function parseAccept(accept: string): MediaRange[] {
  return accept
    .toLowerCase()
    .split(',')
    .map(range => {
      const [name = '', ...parameters] = range.split(';').map(part => part.trim());
      const quality = parameters.find(parameter => parameter.startsWith('q='));
      return { name, quality: quality ? Number(quality.slice(2)) || 0 : 1 };
    });
}

/** The quality of the first of `names`, most specific first, which the client named, or 0. */
function getQuality(ranges: MediaRange[], names: string[]) {
  for (const name of names) {
    const range = ranges.find(candidate => candidate.name === name);
    if (range) return range.quality;
  }
  return 0;
}
