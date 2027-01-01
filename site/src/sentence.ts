/** Join lines which the source wrapped. */
export const unwrap = (text: string) => text.replace(/\s+/g, ' ').trim();

const sentenceBreak = /[.?!] (?=[A-Z`‘“'(\d])/;

/** Split after the first full stop which another sentence follows. */
export function splitFirstSentence(text: string): [string, string] {
  const line = unwrap(text);
  const end = line.search(sentenceBreak);
  return end < 0 ? [line, ''] : [line.slice(0, end + 1), line.slice(end + 2)];
}
