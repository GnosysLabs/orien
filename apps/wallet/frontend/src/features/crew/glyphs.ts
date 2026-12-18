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
