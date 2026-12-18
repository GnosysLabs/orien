import Moon from '@lucide/svelte/icons/moon';
import Flame from '@lucide/svelte/icons/flame';
import Zap from '@lucide/svelte/icons/zap';
import Pickaxe from '@lucide/svelte/icons/pickaxe';
import Gem from '@lucide/svelte/icons/gem';
import Mountain from '@lucide/svelte/icons/mountain';
import Rocket from '@lucide/svelte/icons/rocket';
import Star from '@lucide/svelte/icons/star';
import Sun from '@lucide/svelte/icons/sun';
import Waves from '@lucide/svelte/icons/waves';
import Leaf from '@lucide/svelte/icons/leaf';
import Crown from '@lucide/svelte/icons/crown';
import Shield from '@lucide/svelte/icons/shield';
import Anchor from '@lucide/svelte/icons/anchor';
import Cpu from '@lucide/svelte/icons/cpu';
import Atom from '@lucide/svelte/icons/atom';
import type { CrewGoal } from '../../services/community.ts';
import type { Label, Template } from '../../labels.ts';

// The Market's emblem names (crews.rs EMBLEMS), drawn with Lucide icons.
export const emblems = { moon: Moon, flame: Flame, zap: Zap, pickaxe: Pickaxe, gem: Gem, mountain: Mountain, rocket: Rocket,
  star: Star, sun: Sun, waves: Waves, leaf: Leaf, crown: Crown, shield: Shield, anchor: Anchor, cpu: Cpu, atom: Atom } as const;
export type Emblem = keyof typeof emblems;
export const emblemNames = Object.keys(emblems) as Emblem[];

/** The background colours a crew can pick for its emblem, as the Market lists them. */
export const crewColours = ['violet', 'blue', 'teal', 'green', 'amber', 'orange', 'rose', 'pearl'];
// Each emblem has its own pastel tint until the crew picks a colour.
const tints: Record<string, string> = {
  moon: 'violet', flame: 'rose', zap: 'amber', pickaxe: 'rose', gem: 'teal', mountain: 'blue', rocket: 'orange', star: 'amber',
  sun: 'amber', waves: 'blue', leaf: 'green', crown: 'amber', shield: 'blue', anchor: 'teal', cpu: 'violet', atom: 'teal',
};
export const tintOf = (emblem: string, colour?: string | null) => colour || tints[emblem] || 'pearl';

/** The 8-character code in a pasted invite link or code, else undefined. */
export function inviteCode(text: string) {
  const at = text.indexOf('i=');
  const rest = at >= 0 ? text.slice(at + 2) : text.trim().split('/').pop() ?? '';
  const code = (rest.match(/^[0-9a-f]+/i)?.[0] ?? '').toUpperCase();
  return code.length === 8 ? code : undefined;
}

export const goalText: Record<CrewGoal['goal'], [Label, Label]> = {
  recruit: ['Bring in new miners', 'Each one counts after 10 mining hours'],
  together: ['Mine together', '25 hours for each member, added up'],
  clock: ['Round the clock', 'Someone mining in all 24 hours of a day'],
  full_house: ['Full house', 'Every member mines on the same day'],
};

/** "in 3 days", "in 5 hours", for the weekly reset. */
export function until(seconds: number, now: number, format: (key: Template, ...v: (string | number)[]) => string) {
  const left = Math.max(0, seconds - now);
  const days = Math.floor(left / 86400);
  return days >= 1 ? format(days === 1 ? 'in {0} day' : 'in {0} days', days) : format('in {0} hours', Math.max(1, Math.ceil(left / 3600)));
}
