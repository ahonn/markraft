import { defineCollection } from 'astro:content';
import { glob } from 'astro/loaders';

// The release tooling writes CHANGELOG.md at the repository root. The site renders that file as it is,
// so the changelog page needs no separate upkeep.
const releases = defineCollection({
  loader: glob({ pattern: 'CHANGELOG.md', base: '..', generateId: () => 'changelog' }),
});

export const collections = { releases };
