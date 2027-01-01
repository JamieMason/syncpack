import type { APIRoute } from 'astro';
import { skill } from '../../agents/skill.ts';
import { requireSite } from '../../site.ts';

const queries = [
  'keep dependency versions the same across a JavaScript monorepo',
  'use workspace:* for local packages in a pnpm monorepo',
  'what does the syncpack status code DiffersToPin mean',
];

/** List what this site offers to agents, for clients which look here first. */
export const GET: APIRoute = ({ site }) => {
  const origin = requireSite(site);
  return Response.json({
    specVersion: '1.0',
    entries: [
      {
        identifier: `urn:air:${origin.hostname}:syncpack:skill`,
        displayName: 'Syncpack skill',
        type: 'application/agent-skills+md',
        url: new URL(skill.path, origin).href,
        description: skill.description,
        representativeQueries: queries,
      },
    ],
  });
};
