import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { satoriAstroOG } from 'satori-astro';
import { html } from 'satori-html';
import logo from '../assets/logo.svg?raw';
import type { DocPage } from '../docs.ts';
import { sections } from '../sections.ts';
import { splitFirstSentence } from '../sentence.ts';
import { site } from '../site.ts';
import { stripMarkdown } from '../text.ts';
import { cardSize } from './card-size.ts';
import { readViewBox } from './view-box.ts';

const colours = {
  page: '#11150f',
  mark: '#84cc16',
  strong: '#eff4eb',
  text: '#d3dacd',
  quiet: '#9fab97',
};

// Satori reads neither WOFF2 nor variable fonts, which the pages use.
const readFont = (weight: 400 | 600) => ({
  name: 'Geist',
  data: readFileSync(join(process.cwd(), `src/fonts/geist-latin-${weight}.woff`)),
  style: 'normal' as const,
  weight,
});
const fonts = [readFont(400), readFont(600)];

const scalableLogo = logo.replace(
  /<svg[^>]*>/,
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${readViewBox(logo)}">`,
);
const logoAddress = `data:image/svg+xml,${encodeURIComponent(scalableLogo)}`;

/** Draw the image which stands for a page wherever its link is shared. */
export function drawCard(page: DocPage): Promise<Response> {
  const title = stripMarkdown(page.title);
  const summary = splitFirstSentence(stripMarkdown(page.description))[0];
  const section = page.section ? sections[page.section].label : '';
  const template = html`
    <div style="display: flex; flex-direction: column; width: 100%; height: 100%; padding: 72px 80px; background: ${colours.page}; border-bottom: 12px solid ${colours.mark}; font-family: Geist;">
      <div style="display: flex; align-items: center;">
        <img src="${logoAddress}" style="width: 58px; height: 52px; margin-right: 16px;" />
        <div style="display: flex; font-size: 34px; font-weight: 600; letter-spacing: -0.02em; color: ${colours.strong};">${site.name.toLowerCase()}</div>
        <div style="display: flex; margin-left: auto; font-size: 28px; color: ${colours.quiet};">${section}</div>
      </div>
      <div style="display: flex; flex-direction: column; flex: 1; justify-content: center;">
        <div style="display: flex; font-size: ${getTitleSize(title)}px; font-weight: 600; line-height: 1.1; letter-spacing: -0.035em; color: ${colours.strong};">${title}</div>
        <div style="display: flex; margin-top: 28px; font-size: 36px; line-height: 1.4; color: ${colours.text};">${summary}</div>
      </div>
    </div>
  `;
  return satoriAstroOG({
    template: showSymbols(template) as SatoriTemplate,
    ...cardSize,
  }).toResponse({
    satori: {
      fonts,
      loadAdditionalAsset: (_, text) =>
        Promise.reject(new Error(`The image for ${page.path} has no letter shape for "${text}"`)),
    },
  });
}

type SatoriTemplate = Parameters<typeof satoriAstroOG>[0]['template'];
type CardNode = ReturnType<typeof html>;

/** satori-html escapes `<file-path>` and never turns it back. */
function showSymbols(node: CardNode): CardNode {
  const { children } = node.props;
  if (!children) return node;
  return { ...node, props: { ...node.props, children: showIn(children) } };
}

function showIn(children: NonNullable<CardNode['props']['children']>) {
  if (Array.isArray(children)) return children.map(showSymbols);
  if (typeof children !== 'string') return showSymbols(children);
  return children.replaceAll('&lt;', '<').replaceAll('&gt;', '>').replaceAll('&amp;', '&');
}

/** A status code is one word, so it has to fit on one line. */
function getTitleSize(title: string) {
  if (title.includes(' ')) return title.length <= 50 ? 84 : 68;
  if (title.length <= 20) return 92;
  if (title.length <= 32) return 68;
  return title.length <= 42 ? 52 : 40;
}
