import type { APIRoute } from 'astro';
import { getSkillText, skill } from '../agents/skill.ts';
import { requireSite } from '../site.ts';

// The copies of pages are written once every page is built. See
// `agents/integration.ts`. Only the skill is written here.
export const getStaticPaths = () => [{ params: { path: skill.path.slice(1, -'.md'.length) } }];

export const GET: APIRoute = ({ site }) =>
  new Response(getSkillText(requireSite(site)), {
    headers: { 'Content-Type': 'text/markdown; charset=utf-8' },
  });
