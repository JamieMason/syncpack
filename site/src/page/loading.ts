const externalScript = /<script type="module"(?= src=)/g;
// Lists of names, such as the menu of commands, are set in the code font too.
const codeFontText = /<code|class="code"/;

/**
 * Fetch what a page needs to appear first. The code font is only named in the
 * styles, so browsers find it late unless the head mentions it. No page needs
 * its scripts to appear, so they wait behind everything which it does need.
 */
export function prioritiseRequests(html: string, codeFontUrl: string) {
  const showsCode = codeFontText.test(html);
  return html
    .replace('</head>', showsCode ? `${createFontPreload(codeFontUrl)}</head>` : '</head>')
    .replace(externalScript, '$& fetchpriority="low"');
}

function createFontPreload(url: string) {
  return `<link rel="preload" href="${url}" as="font" type="font/woff2" crossorigin>`;
}
