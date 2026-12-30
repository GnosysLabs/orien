import type { Component } from 'svelte';
import { Icon as Lucide } from '@lucide/svelte';
import { aliases, drawings, names } from 'virtual:v1-icons';
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Icon = Component<any>;

// features/crew/glyphs.ts for the 1.x add-ons, which are one script: the same
// icons and names, from their drawings instead of a component each.
const has = (of: object, name: string) => Object.prototype.hasOwnProperty.call(of, name);
const made = new Map<string, Icon>();
export const glyphNames = names();
export function glyphNow(name: string): Icon | undefined {
  const ready = made.get(name);
  if (ready) return ready;
  const real = has(aliases(), name) ? aliases()[name]! : name;
  if (!has(drawings(), real)) return undefined;
  const icon = { name: real, size: 24, node: drawings()[real]! };
  // An emblem's size and line never change while it's drawn.
  const drawn = ((anchor, props) => Lucide(anchor, { ...props, icon } as never)) as Icon;
  made.set(name, drawn);
  return drawn;
}
export const isGlyph = (name: string) => !!glyphNow(name);
export const glyph = async (name: string) => glyphNow(name);
