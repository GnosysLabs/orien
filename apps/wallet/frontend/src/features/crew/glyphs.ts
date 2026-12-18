import type { Component } from 'svelte';
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Icon = Component<any>;

// Every Lucide icon and alias, each in its own chunk, loaded only when a crew uses it or
// the picker shows it. The Market keeps the same names (crew_glyphs.txt).
const loaders = import.meta.glob<{ default: Icon }>('/node_modules/@lucide/svelte/dist/icons/*.js');
const byName = new Map(Object.entries(loaders).map(([path, load]) => [path.slice(path.lastIndexOf('/') + 1, -'.js'.length), load]));
const loaded = new Map<string, Icon>();

/** All glyph names, A to Z. */
export const glyphNames = [...byName.keys()].sort();

export const isGlyph = (name: string) => byName.has(name);

/** The icon already in memory, if it is. */
export const glyphNow = (name: string) => loaded.get(name);

export async function glyph(name: string): Promise<Icon | undefined> {
  const ready = loaded.get(name);
  if (ready) return ready;
  const load = byName.get(name);
  if (!load) return undefined;
  const icon = (await load()).default;
  loaded.set(name, icon);
  return icon;
}

/** Names matching a search, best first: whole word, then start, then
 * anywhere. With no search, the popular ones. */
export function searchGlyphs(term: string, first: readonly string[], limit = 64): string[] {
  const q = term.trim().toLowerCase().replace(/\s+/g, '-');
  if (!q) return first.filter(isGlyph).slice(0, limit);
  const rank = (n: string) => n === q ? 0 : n.split('-').includes(q) ? 1 : n.startsWith(q) ? 2 : n.includes(q) ? 3 : 9;
  return glyphNames.map(n => [rank(n), n] as const).filter(([r]) => r < 9)
    .sort((a, b) => a[0] - b[0] || a[1].length - b[1].length || a[1].localeCompare(b[1])).slice(0, limit).map(([, n]) => n);
}
