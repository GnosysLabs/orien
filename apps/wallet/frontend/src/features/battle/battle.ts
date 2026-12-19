// Orien's adventure battles, "Back Through the Checkpoints": the shapes the
// Market sends (crates/market/src/battle) and what the app works out from
// them. One Orien a side is in the arena; each turn you pick one of its four
// moves or swap to the bench. The Market runs every battle from a seed and
// the picks; the app only draws what it answers and animates the log.

import type { Look } from '../../services/community.ts';
import type { Label } from '../../labels.ts';
import type { Evo } from '../pets/orien.ts';
import type { Outfit } from '../pets/outfits.ts';

export type ClassKey = 'solar' | 'astral' | 'grove' | 'tidal' | 'ember' | 'storm';
export type BossKey = 'split' | 'rewind' | 'first_checkpoint';
export type StatusKey = 'burn' | 'slow' | 'weak' | 'dazzle' | 'dodge' | 'guard' | 'reflect' | 'cheer' | 'charge' | 'crit' | 'steady';
export type Outcome = 'won' | 'lost';
export type Stats = { vigor: number; speed: number; spirit: number; focus: number };

/** Who an Orien belongs to, when it isn't yours. */
export type Owner = { name: string; picture?: string | null; look?: Look | null };
export type OrienLook = { kind: 'orien'; seed: number; outfit?: Outfit | null; stage: string; evo?: Evo; owner?: Owner | null };
export type StrayLook = { kind: 'stray'; seed: number; class: ClassKey; boss: BossKey | null };

/** A fighter at full health before a battle, or as it stands in one. `slot` 0 is the front of the line. */
export type Fighter = {
  slot: number; name: string; class: ClassKey; cards: string[]; eyes: string | null; stats: Stats;
  hp: number; max_hp: number; asleep: boolean; active?: boolean;
  /** Uses left of each of its four moves (your own side only; the foe's is empty). */
  uses?: number[];
  statuses: { status: StatusKey; rounds?: number }[];
  boss: BossKey | null; look: OrienLook | StrayLook;
};
/** One of your own Oriens. `id` is the owner's account. */
export type Orien = Fighter & {
  id: number; seed: number; stage: string; evo?: Evo;
  battle_level?: number; battle_xp?: number; level_xp?: number; next_xp?: number | null;
  fed: boolean; outfit?: Outfit | null;
};
/** An Orien a crewmate or district neighbour lends for the adventure. */
export type Lender = Orien & { owner: Owner & { id: number }; via: 'crew' | 'district' };

export type Stage = {
  n: number; name: string; boss: boolean; open: boolean; cleared: boolean; rewarded: boolean;
  /** Paid on its first win while able to earn. */
  rays: number; strays: Fighter[];
};
export type Chapter = { n: number; name: string; boss: string; open: boolean; stages: Stage[] };
export type Card = {
  key: string; part: string; variant: string; class: ClassKey; name: string;
  power: number; uses: number; priority: number; effect: string;
};
export type Trait = { eyes: string; name: string; text: string };
export type Member = { id: number; borrowed: boolean };
/** Today's battle Rays: what the game paid (`cap` a day), the daily goal and why nothing is earned, if so. */
export type DayRays = {
  today: number; cap: number; owed: number; wins: number; goal: number; goal_rays: number; goal_paid: boolean;
  earning: boolean; why: string | null;
};
export type Weather = 'clear' | 'wind' | 'rain' | 'fog' | 'storm' | 'snow';
export type Sky = { weather: Weather; night: boolean; boost: ClassKey | null };
export type Adventure = {
  chapters: Chapter[]; oriens: Orien[]; lenders: Lender[];
  /** The last team fielded, front first, or a default. */
  team: Member[];
  rays: DayRays; sky: Sky; cards: Card[]; traits: Trait[];
  /** An unfinished battle to pick up again. */
  battle: BattleResponse | null;
};

/** One of the four moves of your active Orien. `edge`: its class against the foe's active one. */
export type Move = { i: number; card: string; uses: number; max: number; edge: -1 | 0 | 1; usable: boolean };
export type View = {
  /** The step counter the Market checks a pick against. */
  round: number; /** The turn shown to people. */ turn: number; dawn: number; night: boolean; weather: ClassKey | null;
  sides: [Fighter[], Fighter[]]; active: [number, number]; must_swap: boolean; moves: Move[];
  outcome: Outcome | null;
};
type At = { side: 0 | 1; slot: number };
/** What happened in a turn, in play order. Side 0 is you. */
export type BattleEvent =
  | { t: 'turn'; n: number }
  | At & { t: 'swap'; from: number }
  | At & { t: 'move'; card: string; uses: number }
  | At & { t: 'hit'; from_side: 0 | 1; from_slot: number; card: string; damage: number; hp: number; crit: boolean; edge: -1 | 0 | 1 }
  | At & { t: 'miss'; why: 'dodge' | 'dazzle' }
  | At & { t: 'hurt'; damage: number; hp: number; why: 'burn' | 'dawn' | 'reflect' | 'recoil' }
  | At & { t: 'heal'; amount: number; hp: number }
  | At & { t: 'status'; status: StatusKey; on: boolean }
  | At & { t: 'stand'; why: 'second_wind' }
  | At & { t: 'sleep' }
  | At & { t: 'boss'; what: 'split' | 'rewind'; hp: number }
  | At & { t: 'fail'; why: 'again' }
  | { t: 'dawn'; damage: number }
  | { t: 'end'; outcome: Outcome };
export type BattleXpOrien = {
  id: number; name: string; seed: number; stage: string; outfit?: Outfit | null;
  gained: number; xp: number; level_xp: number; next_xp: number | null;
  before_level: number; after_level: number; before_evo: Evo; after_evo: Evo;
  evolved: boolean; leveled_up: boolean;
};
export type BattleResult = {
  outcome: Outcome; first_clear: boolean;
  rays: { first: number; goal: number; paid: number; owed: number; why: string | null };
  xp?: { gained: number; oriens: BattleXpOrien[] };
  next: { chapter: number; stage: number } | null;
};
export type BattleResponse = {
  id: number; chapter: number; stage: number; stage_name: string; state: View; log: BattleEvent[];
  result: BattleResult | null;
};

export const CLASS_COLOURS: Record<ClassKey, string> = {
  solar: '#ffcf6a', astral: '#b9a6ff', grove: '#8fdc7a', tidal: '#5fd0ff', ember: '#ff8a5c', storm: '#9fb4d8',
};
export const CLASS_NAMES = {
  solar: 'Solar', astral: 'Astral', grove: 'Grove', tidal: 'Tidal', ember: 'Ember', storm: 'Storm',
} as const satisfies Record<ClassKey, Label>;
/** Each chapter's colour on the map, as the plan drew them. */
export const CHAPTER_COLOURS = ['#9fb4d8', '#b9a6ff', '#ffcf6a'];
export const LINE = ['Front', 'Middle', 'Rear'] as const satisfies readonly Label[];

/** A status as a word that fits "{0} is …!". */
export const STATUS_NAMES = {
  burn: 'Burned', slow: 'Slowed', weak: 'Weakened', dazzle: 'Dazzled', dodge: 'Dodging', guard: 'Guarding', reflect: 'Reflecting',
  cheer: 'Cheered', charge: 'Charged', crit: 'Sharp', steady: 'Steady',
} as const satisfies Record<StatusKey, Label>;
export const STATUS_TEXTS = {
  burn: 'Loses 8% of its health at the end of each turn it burns.',
  slow: 'It moves last this turn.',
  weak: 'Its next attack deals less damage.',
  dazzle: 'Its next attack misses.',
  dodge: 'Dodges every attack this turn.',
  guard: 'Takes half damage this turn.',
  reflect: 'Sends back half the damage it takes this turn.',
  cheer: 'Its next attack deals +25%.',
  charge: 'Its next attack deals +60%.',
  crit: 'Its next attack is a sure critical hit.',
  steady: 'Takes 5% less damage.',
} as const satisfies Record<StatusKey, Label>;

/** Each boss's own rule (crates/market/src/battle/engine.rs Boss). */
export const BOSS_TEXTS = {
  split: 'Two heads: its attacks strike twice, for 60% each.',
  rewind: 'Once, when it first drops under half health, it goes back to the health it had two turns before.',
  first_checkpoint: 'Takes 25% less damage while another of its team is standing.',
} as const satisfies Record<BossKey, Label>;

export const SKY_NAMES = {
  clear: 'Clear skies', wind: 'Wind', rain: 'Rain', fog: 'Fog', storm: 'Thunderstorm', snow: 'Snow',
} as const satisfies Record<Weather, Label>;
export const skyName = (sky: Sky): Label => sky.weather === 'clear' && sky.night ? 'Clear night' : SKY_NAMES[sky.weather];

export const MAX_BORROWED = 2;

/** How much Dawn takes in round `round` when it starts in round `dawn`. */
export const dawnBite = (round: number, dawn: number) => round < dawn ? 0 : 30 + 15 * (round - dawn);

export const fighterAt = (sides: Fighter[][], side: number, slot: number) =>
  sides[side]?.find(fighter => fighter.slot === slot);

/** The battle as the log has played so far: turn, who is in the arena and every fighter. */
export type Shown = { round: number; turn: number; active: [number, number]; sides: Fighter[][] };

/** One event's mark on what is shown. Fighters are copied, never changed in place. */
export function apply(shown: Shown, event: BattleEvent): Shown {
  const change = (side: number, slot: number, update: (fighter: Fighter) => Partial<Fighter>): Shown => ({
    ...shown,
    sides: shown.sides.map((line, s) => s !== side ? line
      : line.map(fighter => fighter.slot === slot ? { ...fighter, ...update(fighter) } : fighter)),
  });
  switch (event.t) {
    case 'turn': return { ...shown, turn: event.n };
    case 'swap': {
      const active = [...shown.active] as [number, number];
      active[event.side] = event.slot;
      return { ...shown, active };
    }
    case 'move': return event.side ? shown : change(0, event.slot, fighter => {
      const at = fighter.cards.indexOf(event.card);
      if (at < 0 || !fighter.uses) return {};
      const uses = [...fighter.uses];
      uses[at] = event.uses;
      return { uses };
    });
    case 'hit': case 'hurt': case 'heal': case 'boss': return change(event.side, event.slot, () => ({ hp: event.hp }));
    case 'stand': return change(event.side, event.slot, fighter => ({ hp: Math.max(1, fighter.hp) }));
    case 'sleep': return change(event.side, event.slot, () => ({ asleep: true, hp: 0, statuses: [] }));
    case 'status': return change(event.side, event.slot, fighter => ({
      statuses: event.on
        ? fighter.statuses.some(s => s.status === event.status) ? fighter.statuses : [...fighter.statuses, { status: event.status }]
        : fighter.statuses.filter(s => s.status !== event.status),
    }));
    default: return shown;
  }
}

/** The classes in their three groups: each group beats the next (Bright > Wild > Tempest > Bright). */
export const GROUPS = [
  { name: 'Bright', classes: ['solar', 'astral'] },
  { name: 'Wild', classes: ['grove', 'tidal'] },
  { name: 'Tempest', classes: ['ember', 'storm'] },
] as const satisfies readonly { name: Label; classes: readonly ClassKey[] }[];

/** The one pick for a move (0 to 3) or for swapping to a slot (4 to 6). */
export const swapPick = (slot: number) => 4 + slot;

/** What went wrong, as a label: the Market's own English reason when it gave one (translated by the caller with tr()),
 *  or the usual words for a code. */
export function failure(error: unknown): string {
  if (typeof error === 'string' && /\s/.test(error)) return error;
  switch (error) {
    case 'not-found': return 'The adventure isn’t open on Orien Network yet.';
    case 'signed-out': case 'account-changed': case 'locked': return 'Sign in to Orien Network';
    case 'slow-down': return 'Too many requests. Try again in a moment.';
    case 'unconfirmed': return 'The result is uncertain. Refresh before trying again.';
    case 'refused': case 'invalid': return 'Orien Network didn’t accept that. Check the details and try again.';
    default: return 'Couldn’t reach Orien Network. Try again.';
  }
}
