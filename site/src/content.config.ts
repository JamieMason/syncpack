import { defineCollection } from 'astro:content';
import { docsLoader } from '@astrojs/starlight/loaders';
import { docsSchema } from '@astrojs/starlight/schema';
import { glob } from 'astro/loaders';
import { z } from 'astro/zod';
import { faqTopics, statusKinds } from './sections.ts';

const keysOf = <T extends object>(record: T) => Object.keys(record) as [keyof T & string, ...(keyof T & string)[]];

const schema = docsSchema({
  extend: z.object({
    topic: z.enum(keysOf(faqTopics)).optional(),
    status: z.enum(keysOf(statusKinds)).optional(),
  }),
});

export const collections = {
  docs: defineCollection({ loader: docsLoader(), schema }),
  faq: defineCollection({
    loader: glob({ pattern: '**/*.mdx', base: './src/faq' }),
    schema,
  }),
};
