import { execFileSync } from 'node:child_process';

/** The date of the last commit to each file, such as `2026-12-29`. */
export type History = ReadonlyMap<string, string>;

let history: History | undefined;

/** Read the history once, the first time a page needs it. */
function getHistory() {
  history ??= readHistory();
  return history;
}

/**
 * Say when the text of a page last changed, from the history of the files
 * it comes from. A page which was never committed has no date.
 */
export function getLastChanged(
  sources: readonly string[],
  dates: History = getHistory(),
): string | undefined {
  let latest: string | undefined;
  for (const source of sources) {
    const date = dates.get(source);
    if (date && (!latest || date > latest)) latest = date;
  }
  return latest;
}

/** Read the date of every file under `site/`, from the root of the repository. */
export function readHistory(
  git = (...args: string[]) => execFileSync('git', args, { encoding: 'utf8', maxBuffer: 2 ** 28 }),
): History {
  // A shallow clone gives every file the date of its only commit.
  if (git('rev-parse', '--is-shallow-repository').trim() === 'true')
    throw new Error('Fetch the full git history to date the pages');
  const log = git('log', '--format=:%as', '--name-only', '--', ':/site/src');
  const dates = new Map<string, string>();
  let date = '';
  for (const line of log.split('\n')) {
    if (line.startsWith(':')) date = line.slice(1);
    else if (line && date > (dates.get(line) ?? '')) dates.set(line, date);
  }
  return dates;
}
