import { getEntry } from 'astro:content';

/** The changelog entry, rendered by the changelog page. */
export async function changelog() {
  const entry = await getEntry('releases', 'changelog');
  if (!entry) throw new Error('CHANGELOG.md is missing from the repository root.');
  return entry;
}

/** The newest release, read from the first `## <version> (<date>)` heading of the changelog. */
export async function latestRelease() {
  const { body = '' } = await changelog();
  const match = body.match(/^## (\d+\.\d+\.\d+) \((\d{4}-\d{2}-\d{2})\)/m);
  if (!match) throw new Error('CHANGELOG.md has no `## <version> (<date>)` heading.');
  return { version: match[1], date: match[2] };
}
