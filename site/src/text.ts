import { Marked } from 'marked';
import { unwrap } from './sentence.ts';

const marked = new Marked({
  // Set an apostrophe as a book would. Code keeps its straight quotes.
  walkTokens(token) {
    if (token.type === 'text' && !token.tokens) token.text = token.text.replace(/(?<=\p{L})'(?=\p{L})/gu, '’');
  },
});

/** Descriptions may hold code and links. Search results and metadata can't. */
export const stripMarkdown = (text: string) =>
  unwrap(text)
    .replace(/`([^`]*)`/g, '$1')
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1');

export const inlineHtml = (markdown: string) => marked.parseInline(unwrap(markdown), { async: false });

export const blockHtml = (markdown: string) => marked.parse(markdown, { async: false });
