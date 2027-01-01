import type { APIRoute } from 'astro';
import intro from '../agents/llms-intro.md?raw';
import { writeLlmsText } from '../agents/links.ts';
import { skill } from '../agents/skill.ts';
import { getDocPages } from '../docs.ts';
import { requireSite } from '../site.ts';

export const GET: APIRoute = async ({ site }) =>
  new Response(writeLlmsText(intro, await getDocPages(), skill.path, requireSite(site)));
