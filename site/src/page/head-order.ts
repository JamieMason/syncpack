import { AdapterInterface } from '@rviscomi/capo.js/adapters';
import { getWeight } from '@rviscomi/capo.js/rules';
import { type HTMLElement, parse } from 'node-html-parser';

/** Lets Capo's rules read the elements of a parsed page. */
class ParsedPageAdapter extends AdapterInterface {
  override getTagName(element: HTMLElement) {
    return element.tagName.toLowerCase();
  }
  override hasAttribute(element: HTMLElement, name: string) {
    return element.hasAttribute(name);
  }
  override getAttribute(element: HTMLElement, name: string) {
    return element.getAttribute(name) ?? null;
  }
  override getTextContent(element: HTMLElement) {
    return element.textContent;
  }
}

const adapter = new ParsedPageAdapter();
const headPattern = /(?<=<head>).*?(?=<\/head>)/s;

/**
 * Put what the browser needs first at the start of the head. Astro adds
 * styles at the end, so this can only happen once the page is complete.
 * https://rviscomi.github.io/capo.js/user/rules/
 */
export function sortHead(html: string) {
  return html.replace(headPattern, head =>
    parseHead(head)
      .toSorted((a, b) => getWeight(b, adapter) - getWeight(a, adapter))
      .map(element => element.outerHTML)
      .join(''),
  );
}

export function isHeadSorted(html: string) {
  const [head] = headPattern.exec(html) ?? [];
  if (!head) return false;
  const weights = parseHead(head).map(element => getWeight(element, adapter));
  return weights.every((weight, index) => weight <= (weights[index - 1] ?? weight));
}

function parseHead(head: string) {
  return parse(head, {
    blockTextElements: { script: true, style: true },
  }).children;
}
