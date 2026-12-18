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

/** The glyphs the picker opens on: popular, fun ones. Search finds the rest of Lucide. */
export const popularGlyphs = [
  'moon', 'flame', 'zap', 'pickaxe', 'gem', 'mountain', 'rocket', 'star', 'sun', 'waves', 'leaf', 'crown', 'shield', 'anchor', 'cpu', 'atom',
  'cat', 'dog', 'bird', 'fish', 'rabbit', 'squirrel', 'turtle', 'snail', 'rat', 'panda', 'paw-print', 'bug', 'ghost', 'skull', 'heart', 'smile',
  'trophy', 'swords', 'axe', 'hammer', 'shovel', 'drill', 'flask-conical', 'brain', 'eye', 'hand-metal', 'gamepad-2', 'dice-5', 'puzzle', 'target',
  'music', 'headphones', 'guitar', 'drum', 'radio', 'coffee', 'pizza', 'beer', 'cherry', 'banana', 'grape', 'cake', 'ice-cream-cone', 'croissant', 'egg',
  'snowflake', 'cloud-lightning', 'tornado', 'rainbow', 'volcano', 'sparkles', 'wand-sparkles', 'orbit', 'satellite', 'telescope', 'globe', 'compass',
  'castle', 'tent', 'trees', 'flower-2', 'sprout', 'feather', 'bone', 'diamond', 'infinity', 'hexagon', 'key', 'flag', 'sailboat', 'ship', 'plane',
  'bike', 'car', 'train-front', 'bitcoin', 'coins', 'piggy-bank', 'factory', 'server',
];

/** The background colours a crew can pick for its emblem, as the Market lists them. */
export const crewColours = ['violet', 'blue', 'teal', 'green', 'amber', 'orange', 'rose', 'pearl'];
// Each emblem has its own pastel tint until the crew picks a colour.
const tints: Record<string, string> = {
  moon: 'violet', flame: 'rose', zap: 'amber', pickaxe: 'rose', gem: 'teal', mountain: 'blue', rocket: 'orange', star: 'amber',
  sun: 'amber', waves: 'blue', leaf: 'green', crown: 'amber', shield: 'blue', anchor: 'teal', cpu: 'violet', atom: 'teal',
};
export const tintOf = (emblem: string, colour?: string | null) => colour || tints[emblem] || 'pearl';

/** The code of a crew invite link inside a chat message, if it has one. */
export const crewInviteIn = (body?: string | null) => /orien\.network\/c\/[^\s?]*\?i=([0-9a-f]{8})/i.exec(body ?? '')?.[1];

/** The 8-character code in a pasted invite link or code, else undefined. */
export function inviteCode(text: string) {
  const at = text.indexOf('i=');
  const rest = at >= 0 ? text.slice(at + 2) : text.trim().split('/').pop() ?? '';
  const code = (rest.match(/^[0-9a-f]+/i)?.[0] ?? '').toUpperCase();
  return code.length === 8 ? code : undefined;
}

export const goalText: Record<CrewGoal['goal'], [Label, Label]> = {
  recruit: ['Welcome new members', 'Invite a newcomer who mines 10 qualifying hours or stakes 100 ORN for 72 hours within 7 days.'],
  together: ['Pool your hours', 'Share the work. Everyone’s mining hours add up.'],
  clock: ['Cover all 24 hours', 'Have someone mining each hour of one UTC day.'],
  full_house: ['Everyone counts', 'Get 80% of the crew active by mining or staking.'],
  stake_hold: ['Stay staked', 'Hold the crew total all week, with at least 3 members holding 100 ORN each.'],
  stake_spread: ['Back multiple validators', 'Keep at least 100 ORN on each qualifying validator all week.'],
  stake_more: ['Keep it going', 'Bring back 80% of last week’s active members, at least 3 people.'],
};

export const grantNames: Label[] = [
  goalText.recruit[0], goalText.together[0], goalText.clock[0], goalText.full_house[0],
  goalText.stake_hold[0], goalText.stake_spread[0], goalText.stake_more[0],
  'Welcome three new members', 'Three newcomers returned',
];

/** "in 3 days", "in 5 hours", for the weekly reset. */
export function until(seconds: number, now: number, format: (key: Template, ...v: (string | number)[]) => string) {
  const left = Math.max(0, seconds - now);
  const days = Math.floor(left / 86400);
  return days >= 1 ? format(days === 1 ? 'in {0} day' : 'in {0} days', days) : format('in {0} hours', Math.max(1, Math.ceil(left / 3600)));
}
