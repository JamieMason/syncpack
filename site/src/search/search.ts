/** One page which a search can find. */
export interface SearchEntry {
  title: string;
  path: string;
  summary: string;
  /** Such as `Status codes`. A page outside every section, such as the one for agents, has none. */
  section: string;
}

export interface SearchRequest {
  query: string;
  /** Keep only entries in this section, by its label. */
  section?: string | undefined;
}

export interface SearchResults {
  /** The closest entry comes first. */
  entries: SearchEntry[];
  /** The words of the query which none of the entries match. */
  missedWords: string[];
}

const nameSeparator = /[^a-z0-9]+/;
const querySeparator = /[^\p{L}\p{N}]+/u;
// "Pinning" is "pin", but "missing" is "miss" and "installing" is "install".
const doubledConsonant = /([^aeioulsz])\1$/;
const vowel = /[aeiouy]/;

const splitWords = (text: string) =>
  text
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .toLowerCase()
    .split(nameSeparator)
    .filter(Boolean);

// Words which shape a question without saying what it is about.
const fillerWords = new Set(
  'a an and any are as at be between by can difference do does for from have how i in into is it like me my of on or something that the there this to use using versus vs want what when which why with without you'.split(
    ' ',
  ),
);

/** Match "pinning" with "pin", "groups" with "group" and "properties" with "property". */
function toStem(word: string) {
  if (word.endsWith('ies') && word.length > 4) return `${word.slice(0, -3)}y`;
  const suffix = ['ing', 'es', 'ed', 's'].find(
    ending => word.endsWith(ending) && isStem(word.slice(0, -ending.length), ending),
  );
  const stem = suffix ? word.slice(0, -suffix.length) : word;
  return suffix === 'ing' || suffix === 'ed' ? stem.replace(doubledConsonant, '$1') : stem;
}

// "String" is not "str" and "ing", and "speed" is not "spe" and "ed".
const isStem = (stem: string, suffix: string) =>
  stem.length >= 3 && vowel.test(stem) && !(suffix === 'ed' && stem.endsWith('e'));

/** A word of one letter, or one such as "the", matches nearly every page. */
export const isVague = (word: string) => word.length < 2 || fillerWords.has(word);

/**
 * Rank entries for a query. The page and the agent tools both use this.
 * A question rarely uses only our words, so an entry may miss some of them
 * if it still scores at least half as well as the best one.
 */
export function search(entries: readonly SearchEntry[], { query, section }: SearchRequest): SearchResults {
  const words = query.toLowerCase().split(querySeparator).filter(Boolean);
  if (words.length === 0 && !section) return { entries: [], missedWords: [] };
  const candidates = section ? entries.filter(entry => entry.section === section) : entries;
  // With only a filter to go on, there are no words to miss.
  if (words.length === 0) {
    const byTitle = (a: SearchEntry, b: SearchEntry) => a.title.localeCompare(b.title, 'en');
    return { entries: candidates.toSorted(byTitle), missedWords: [] };
  }
  const subjects = words.filter(word => !isVague(word));
  // `is` and `in` start status codes too, so a query can hold nothing else.
  const terms = subjects.length > 0 ? subjects : words.filter(word => word.length > 1);
  const score = subjects.length > 0 ? scoreTerm : scoreNameStart;
  const scoresByTerm = terms.map(term => candidates.map(entry => score(entry, term)));
  const weights = scoresByTerm.map(getRarity);
  const scored = candidates.map((entry, index) => {
    const scores = scoresByTerm.map(ofTerm => ofTerm[index] ?? 0);
    const weighted = scores.map((score, term) => score * (weights[term] ?? 1));
    // Matching most of a question beats matching one of its words well.
    const coverage = (scores.filter(isMatch).length / terms.length) ** 2;
    return {
      entry,
      scores,
      score: sum(weighted) * coverage + scoreName(entry, words) + scoreWordOrder(entry, words),
    };
  });
  const matching = scored.filter(({ scores }) => scores.some(isMatch));
  const best = Math.max(0, ...matching.map(({ score }) => score));
  const closest = matching
    .filter(({ scores, score }) => scores.every(isMatch) || score >= best / 2)
    .sort(
      (a, b) =>
        b.score - a.score ||
        a.entry.title.length - b.entry.title.length ||
        a.entry.title.localeCompare(b.entry.title, 'en'),
    );
  return {
    entries: closest.map(({ entry }) => entry),
    missedWords:
      terms.length > 0 ? terms.filter((_, term) => !closest.some(({ scores }) => isMatch(scores[term] ?? 0))) : words,
  };
}

const isMatch = (score: number) => score > 0;

/** "Pinned" says more about a query than "version", which matches far more. */
function getRarity(scores: readonly number[]) {
  const matching = scores.filter(isMatch).length;
  return Math.log(1 + scores.length / Math.max(1, matching));
}

const sum = (scores: readonly number[]) => scores.reduce((total, score) => total + score, 0);

/** "differs to pin" and "DiffersToPin" name the same status code. */
const fullNameScore = 2000;
function scoreName(entry: SearchEntry, words: readonly string[]) {
  const { name } = getWords(entry);
  return words.join('') === name ? fullNameScore : 0;
}

/** For "pin local", put `RefuseToPinLocal` before the opposite. */
function scoreWordOrder(entry: SearchEntry, words: readonly string[]) {
  const positions = getWords(entry)
    .title.map(word => words.indexOf(word))
    .filter(position => position >= 0);
  const isInOrder = positions.every((position, index) => index === 0 || position > (positions[index - 1] ?? 0));
  return isInOrder && positions.length > 1 ? 1 : 0;
}

interface EntryWords {
  title: string[];
  /** The title as one word, such as `differstopin`. */
  name: string;
  /** Each word of the title, section and summary, and its stem. */
  forms: { title: string[]; section: string[]; summary: string[] };
}

/** Splitting text takes most of the time of a search, so do it once. */
const wordsByEntry = new WeakMap<SearchEntry, EntryWords>();

function getWords(entry: SearchEntry): EntryWords {
  const known = wordsByEntry.get(entry);
  if (known) return known;
  const title = splitWords(entry.title);
  const words = {
    title,
    name: title.join(''),
    forms: {
      title: withStems(title),
      section: withStems(splitWords(entry.section)),
      summary: withStems(splitWords(entry.summary)),
    },
  };
  wordsByEntry.set(entry, words);
  return words;
}

// So that "dependency" finds "dependencies" as "dependencies" finds "dependency".
const withStems = (words: readonly string[]) => [...new Set(words.flatMap(word => [word, toStem(word)]))];

function scoreNameStart(entry: SearchEntry, term: string) {
  const { name } = getWords(entry);
  if (name === term) return 100;
  return name.startsWith(term) ? 60 : 0;
}

function scoreTerm(entry: SearchEntry, term: string) {
  const byName = scoreNameStart(entry, term);
  if (byName > 0) return byName;
  const { name, forms } = getWords(entry);
  const stem = toStem(term);
  const isWordMatch = (word: string) => word.startsWith(stem);
  if (forms.title.some(isWordMatch)) return 40;
  if (name.includes(term)) return 20;
  if (forms.section.some(isWordMatch)) return 15;
  return forms.summary.some(isWordMatch) ? 12 : 0;
}
