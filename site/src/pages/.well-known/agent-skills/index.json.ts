import type { APIRoute } from 'astro';
import { getDigest, getSkillText, skill } from '../../../agents/skill.ts';
import { requireSite } from '../../../site.ts';

/** List the skill where agents look for one, with a digest to check it by. */
export const GET: APIRoute = ({ site }) =>
  Response.json({
    $schema: 'https://schemas.agentskills.io/discovery/0.2.0/schema.json',
    skills: [
      {
        name: skill.name,
        type: 'skill-md',
        description: skill.description,
        url: skill.path,
        digest: getDigest(getSkillText(requireSite(site))),
      },
    ],
  });
