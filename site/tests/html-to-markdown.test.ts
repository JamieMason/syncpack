import { deepEqual, equal } from 'node:assert/strict';
import { createRequire } from 'node:module';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { htmlToMarkdown } from '../src/agents/html-to-markdown.ts';

// Astro makes heading ids with github-slugger, which only it depends on.
const slugger = createRequire(import.meta.resolve('@astrojs/markdown-remark')).resolve('github-slugger');
const { default: GithubSlugger } = await import(pathToFileURL(slugger).href);

const origin = new URL('https://syncpack.dev');
const convert = (html: string) => htmlToMarkdown(html, origin);

test('the title and description come from the page, and its furniture is left out', () => {
  const page = convert(`
    <div class="page-bar"><nav class="breadcrumb">Commands</nav><a href="/command/fix.md">View as Markdown</a></div>
    <h1 id="_top">fix</h1>
    <p class="lead">Autofix mismatches</p>
    <p>Body</p>
    <p class="updated">Last changed <time datetime="2026-12-19">19 December</time></p>`);
  equal(page.title, 'fix');
  equal(page.description, 'Autofix mismatches');
  equal(page.markdown, 'Body');
});

test('links to other pages lead to their copies, keeping the heading', () => {
  const { markdown } = convert(
    '<p><a href="/glossary/#key">key</a>, <a href="/">home</a>, <a href="/search-index.json">index</a>, <a href="https://github.com/x">GitHub</a></p>',
  );
  equal(
    markdown,
    '[key](https://syncpack.dev/glossary.md#key), [home](https://syncpack.dev/index.md), [index](https://syncpack.dev/search-index.json), [GitHub](https://github.com/x)',
  );
});

test('a code block keeps its language and the name of its file', () => {
  const { markdown } = convert(
    '<figure class="code"><figcaption>.syncpackrc.json</figcaption><pre data-language="json" aria-label="Code: .syncpackrc.json"><code><span class="s">{}</span>\n</code></pre></figure><pre data-language="bash"><code>syncpack fix</code></pre>',
  );
  equal(markdown, '```json title=".syncpackrc.json"\n{}\n```\n\n```bash\nsyncpack fix\n```');
});

test('badges, notes and tabs say in words what the page shows', () => {
  const { markdown } = convert(`
    <h3 id="pinversion">pinVersion<span class="badge" data-variant="required">Required</span></h3>
    <h3 id="--config">--config<code class="badge">&lt;file-path&gt;</code></h3>
    <div class="note" role="note"><p class="note-title">Caution</p><p>It deletes them.</p></div>
    <div class="variants"><figure class="variant"><figcaption>Short form</figcaption><p>A</p></figure></div>`);
  equal(
    markdown,
    [
      '### pinVersion\n\n(Required)',
      '### --config\n\n`<file-path>`',
      '> **Caution**\n>\n> It deletes them.',
      '**Short form**\n\nA',
    ].join('\n\n'),
  );
});

test('a list of pages keeps each description', () => {
  const { markdown } = convert(
    '<dl class="rows"><div><dt><a href="/command/fix/">fix</a></dt><dd>Fix mismatches</dd></div></dl>',
  );
  equal(markdown, '- [fix](https://syncpack.dev/command/fix.md): Fix mismatches');
});

test('the description keeps its inline code', () => {
  const page = convert('<h1>Pin</h1><p class="lead">so the <code>*</code> its semver group asks for</p>');
  equal(page.description, 'so the `*` its semver group asks for');
});

test('every link to a heading on the page finds it, as a Markdown renderer names it', () => {
  const page = new URL('https://syncpack.dev/version-groups/ignored/');
  const { markdown } = htmlToMarkdown(
    `
    <h2 id="configuration">Configuration</h2>
    <h3 id="isignored">isIgnored<span class="badge" data-variant="required">Required</span></h3>
    <h3 id="--config">--config<code class="badge">&lt;file-path&gt;</code></h3>
    <h2 id="pnpm-include-is-followed">pnpm <code>include</code> is followed<span class="badge">15.6.0</span></h2>
    <h3 id="namepath">[name].path<span class="badge">Required</span></h3>
    <p><a href="#isignored">a</a> <a href="#--config">b</a> <a href="#pnpm-include-is-followed">c</a> <a href="#namepath">d</a> <a href="/version-groups/ignored/#configuration">e</a></p>`,
    page,
  );
  const slugs = new GithubSlugger();
  const ids = [...markdown.matchAll(/^#{1,6} (.*)$/gm)].map(([, heading = '']) =>
    // A renderer slugs the words it shows, without code marks or escapes.
    slugs.slug(heading.replaceAll('`', '').replace(/\\(.)/g, '$1')),
  );
  const fragments = [...markdown.matchAll(/\]\(https:\/\/syncpack\.dev\/version-groups\/ignored\.md#([^)]*)\)/g)].map(
    ([, fragment]) => fragment,
  );
  deepEqual(fragments, ['isignored', '--config', 'pnpm-include-is-followed', 'namepath', 'configuration']);
  deepEqual(
    fragments.filter(fragment => !ids.includes(fragment ?? '')),
    [],
  );
});
