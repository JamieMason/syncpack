import { getMarkdownPath, paths } from '../paths.ts';
import { skill } from './skill.ts';

export interface ConnectSection {
  id: string;
  title: string;
  blocks: ConnectBlock[];
}

type ConnectBlock = { kind: 'text'; markdown: string } | { kind: 'code'; code: string; language: 'sh'; label: string };

const text = (markdown: string): ConnectBlock => ({ kind: 'text', markdown });

/** Explain each way for an agent to use these docs. The page and its Markdown copy share this. */
export function getConnectSections(origin: URL): ConnectSection[] {
  const toUrl = (path: string) => new URL(path, origin).href;
  const example = getMarkdownPath('/command/fix/');
  const home = getMarkdownPath(paths.home);
  return [
    {
      id: 'skill',
      title: 'Add the skill',
      blocks: [
        text(
          `The [syncpack skill](${toUrl(skill.path)}) is a short file which teaches an agent the commands, how version groups work and how to read a status code. An agent loads it only when it needs it.`,
        ),
        text(
          'This command adds it to a project for Claude Code. Other agents may read skills from a different folder.',
        ),
        {
          kind: 'code',
          language: 'sh',
          label: 'Add the skill to a project',
          code: `mkdir -p .claude/skills/${skill.name}\ncurl -fsSL -o .claude/skills/${skill.name}/SKILL.md \\\n  ${toUrl(skill.path)}`,
        },
      ],
    },
    {
      id: 'markdown',
      title: 'Read the docs as Markdown',
      blocks: [
        text(
          `Every page has a Markdown copy. Select **View as Markdown** at the top of the page, or replace the last \`/\` of its address with \`.md\`, as in [${example}](${toUrl(example)}). The home page's copy is [${home}](${toUrl(home)}). Start from [llms.txt](${toUrl(paths.llms)}), which lists every page.`,
        ),
        text(
          `To load a whole section at once, such as every status code, choose one from [llms-full.txt](${toUrl(paths.llmsFull)}).`,
        ),
      ],
    },
    {
      id: 'browser',
      title: 'Use an agent in the browser',
      blocks: [
        text(
          'Every page offers three tools to an agent built into the browser, through [WebMCP](https://developer.chrome.com/docs/ai/webmcp). `search_docs` finds commands, options, status codes and guides. `read_page` returns whole pages. `open_page` takes you to the page it found. Browser support is still experimental.',
        ),
      ],
    },
  ];
}
