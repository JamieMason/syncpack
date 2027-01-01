import type { ElementContent, Root, RootContent } from 'hast';
import type { AstroUserConfig } from 'astro';

type ShikiConfig = NonNullable<NonNullable<AstroUserConfig['markdown']>['shikiConfig']>;
type Transformer = NonNullable<ShikiConfig['transformers']>[number];

/**
 * Which parts of the code share a colour. A more specific scope wins, so some
 * only undo a broader one. The pages show JSON, YAML, TOML, shell commands,
 * diffs and a little TypeScript.
 *
 * Shiki writes a colour on every token. Short class names keep pages small
 * and leave the colours to the stylesheet, so these values are only labels.
 */
const tokens = {
  k: {
    label: '#000001',
    scope: [
      'keyword.control',
      'keyword.other',
      'storage.type.class.ts',
      'variable.other.property',
      'support.type.property-name',
      'entity.name.tag',
      'variable.other.key',
      'entity.name.section',
      'storage.modifier.export',
    ],
  },
  o: {
    label: '#000002',
    scope: [
      'keyword.operator',
      'storage.type.function.arrow.ts',
      'entity.name.type.ts',
      'punctuation.accessor.ts',
      'constant.other.option',
    ],
  },
  f: {
    label: '#000003',
    scope: ['entity.name.function', 'support.function', 'meta.function-call', 'meta.method.declaration.ts'],
  },
  s: { label: '#000004', scope: ['string'] },
  n: { label: '#000005', scope: ['constant.numeric'] },
  b: {
    label: '#000006',
    scope: ['constant.language', 'variable.language.this'],
  },
  t: {
    label: '#000007',
    scope: [
      'storage.type',
      'storage.modifier.ts',
      'entity.name.type',
      'keyword.operator.new.ts',
      'meta.type.annotation.ts',
    ],
  },
  p: {
    label: '#000008',
    scope: ['punctuation', 'punctuation.definition.string', 'meta.brace'],
  },
  c: {
    label: '#000009',
    scope: ['comment', 'punctuation.definition.comment'],
  },
  i: { label: '#00000a', scope: ['markup.inserted'] },
  d: { label: '#00000b', scope: ['markup.deleted'] },
} as const;

/** Names of values stay white, even inside a call. */
const plain = {
  label: '#ffffff',
  scope: ['variable.other', 'variable.parameter.ts'],
} as const;

const classByLabel = new Map<string, string>(Object.entries(tokens).map(([name, { label }]) => [label, name]));

const theme = {
  name: 'syncpack',
  type: 'dark' as const,
  fg: plain.label,
  bg: '#000000',
  tokenColors: [...Object.values(tokens), plain].map(({ label, scope }) => ({
    scope: [...scope],
    settings: { foreground: label },
  })),
};

interface Token {
  text: string;
  className: string | undefined;
}

/** Neighbours with one colour need one element. Spaces take any colour. */
function mergeNeighbours(merged: Token[], token: Token) {
  const previous = merged.at(-1);
  if (previous && (previous.className === token.className || !token.text.trim())) previous.text += token.text;
  else merged.push({ ...token });
  return merged;
}

/** Read `title="…"` and `label="…"` from the text after the fence. */
export function readCodeMeta(raw: string | undefined) {
  const fields = new Map<string, string>();
  for (const [, name = '', value = '""'] of (raw ?? '').matchAll(/(\w+)=("(?:[^"\\]|\\.)*")/g))
    fields.set(name, JSON.parse(value));
  const title = fields.get('title');
  const label = fields.get('label') ?? title;
  return { title, label };
}

/** Write a label as `readCodeMeta` reads it. */
export const writeCodeLabel = (label: string) => `label=${JSON.stringify(label)}`;

const compactTokens: Transformer = {
  name: 'syncpack-compact-tokens',
  pre(node) {
    const isWrapped = String(node.properties.style).includes('pre-wrap');
    // Keyboard users need to reach a block before they can scroll it.
    const { label } = readCodeMeta(this.options.meta?.__raw);
    if (!label) throw new Error('Say what this block of code is for');
    const { itemprop } = node.properties;
    node.properties = isWrapped ? { class: 'wrap' } : { tabindex: '0', role: 'group', 'aria-label': `Code: ${label}` };
    // The Markdown copy of the page keeps the language of each block.
    node.properties['data-language'] = this.options.lang;
    if (itemprop) node.properties.itemprop = itemprop;
  },
  code(node) {
    node.children = this.tokens.flatMap((line, index) => {
      const tokensInLine = line
        .map(token => ({
          text: token.content,
          className: classByLabel.get(token.color?.toLowerCase() ?? ''),
        }))
        .reduce(mergeNeighbours, []);
      const newline = index > 0 ? [{ type: 'text' as const, value: '\n' }] : [];
      return [
        ...newline,
        ...tokensInLine.map(({ text, className }) => {
          const value = { type: 'text' as const, value: text };
          return className
            ? {
                type: 'element' as const,
                tagName: 'span',
                properties: { class: className },
                children: [value],
              }
            : value;
        }),
      ];
    });
  },
  /** A block from a file shows the file's name above it. */
  root(root): Root {
    const { title } = readCodeMeta(this.options.meta?.__raw);
    if (!title) return root;
    return {
      ...root,
      children: [
        {
          type: 'element',
          tagName: 'figure',
          properties: { class: 'code' },
          children: [
            {
              type: 'element',
              tagName: 'figcaption',
              properties: {},
              children: [{ type: 'text', value: title }],
            },
            ...root.children.filter(isElementContent),
          ],
        },
      ],
    };
  },
};

export const highlighting: ShikiConfig = {
  theme,
  transformers: [compactTokens],
};

/** A highlighted block has no doctype, but its type allows one. */
const isElementContent = (node: RootContent): node is ElementContent => node.type !== 'doctype';
