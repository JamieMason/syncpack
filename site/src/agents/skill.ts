import { createHash } from 'node:crypto';
import { resolveLinks } from './links.ts';
import source from './skill.md?raw';

const readField = (name: string) => {
  const value = new RegExp(`^${name}: (.+)$`, 'm').exec(source)?.[1];
  if (!value) throw new Error(`skill.md needs a ${name}`);
  return value;
};

const name = readField('name');

/** The skill which teaches a coding agent to use syncpack. */
export const skill = {
  name,
  description: readField('description'),
  path: `/.well-known/agent-skills/${name}/SKILL.md`,
};

/** The skill as an agent reads it, away from the site. */
export const getSkillText = (origin: URL) => resolveLinks(source, origin);

export const getDigest = (text: string) => `sha256:${createHash('sha256').update(text).digest('hex')}`;
