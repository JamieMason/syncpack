import { isVague } from './search.ts';

// A ranked list loses its use long before its end, but a list of names doesn't.
const closestShown = 50;

interface ShowRequest {
  hasQuery: boolean;
  isShowingAll: boolean;
}

/** How many results to list at first. Every one is a click away. */
export const countShown = (count: number, { hasQuery, isShowingAll }: ShowRequest) =>
  hasQuery && !isShowingAll ? Math.min(count, closestShown) : count;

interface ResultCounts {
  count: number;
  shown: number;
  missedWords: readonly string[];
  hasSection: boolean;
}

export function describeResults({ count, shown, missedWords, hasSection }: ResultCounts) {
  if (count === 0) return describeNothing(missedWords, hasSection);
  const total = count === 1 ? '1 result' : `${count} results`;
  const notes = [
    missedWords.length > 0 && `None mentions “${missedWords.join('”, “')}”.`,
    shown < count && `Showing the closest ${shown}.`,
  ].filter(Boolean);
  return notes.length > 0 ? `${total}. ${notes.join(' ')}` : total;
}

function describeNothing(missedWords: readonly string[], hasSection: boolean) {
  const isAllVague = missedWords.length > 0 && missedWords.every(isVague);
  return [
    'Nothing matches.',
    isAllVague && 'Words of one letter and common words such as “the” are too vague to search for.',
    hasSection ? 'Try another word, or search every section.' : 'Try another word.',
  ]
    .filter(Boolean)
    .join(' ');
}
