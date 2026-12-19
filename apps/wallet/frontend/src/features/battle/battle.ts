// Orien's adventure battles, "Back Through the Checkpoints": the shapes the
// Market sends (crates/market/src/battle) and what the app works out from
// them. The Market runs every battle from a seed and the card picks; the app
// only draws what it answers and animates the log of what happened.

import type { Look } from '../../services/community.ts';
import type { Label } from '../../labels.ts';
import type { Outfit } from '../pets/outfits.ts';

export type ClassKey = 'solar' | 'astral' | 'grove' | 'tidal' | 'ember' | 'storm';
export type BossKey = 'split' | 'rewind' | 'first_checkpoint';
export type StatusKey = 'burn' | 'jam' | 'gust' | 'dazzle' | 'hop' | 'reflect' | 'cheer' | 'steady';
export type Outcome = 'won' | 'lost';
export type Stats = { vigor: number; speed: number; spirit: number; focus: number };

/** Who an Orien belongs to, when it isn't yours. */
export type Owner = { name: string; picture?: string | null; look?: Look | null };
export type OrienLook = { kind: 'orien'; seed: number; outfit?: Outfit | null; stage: string; owner?: Owner | null };
export type StrayLook = { kind: 'stray'; seed: number; class: ClassKey; boss: BossKey | null };

/** A fighter at full health before a battle, or as it stands in one. `slot` 0 is the front of the line. */
export type Fighter = {
  slot: number; name: string; class: ClassKey; cards: string[]; eyes: string | null; stats: Stats;
  hp: number; max_hp: number; shield: number; asleep: boolean;
  statuses: { status: StatusKey; rounds?: number }[];
  boss: BossKey | null; look: OrienLook | StrayLook;
};
/** One of your own Oriens. `id` is the owner's account. */
export type Orien = Fighter & { id: number; seed: number; stage: string; fed: boolean; outfit?: Outfit | null };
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
  energy: number; attack: number; shield: number; effect: string;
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

export type HandCard = { uid: number; card: string; slot: number; cost: number };
export type View = {
  round: number; energy: number; energy_max: number; dawn: number; night: boolean; weather: ClassKey | null;
  sides: [Fighter[], Fighter[]]; hand: HandCard[]; deck: number; discard: number; enemy_hand: number;
  outcome: Outcome | null;
};
type At = { side: 0 | 1; slot: number };
/** What happened in a round, in play order. Side 0 is you. */
export type BattleEvent =
  | { t: 'round'; n: number; energy: number }
  | At & { t: 'play'; card: string; uid: number }
  | At & { t: 'shield'; amount: number; shield: number }
  | At & { t: 'hit'; from_side: 0 | 1; from_slot: number; card: string; damage: number; blocked: number;
    hp: number; shield: number; crit: boolean; edge: -1 | 0 | 1 }
  | At & { t: 'miss'; why: 'hop' | 'dazzle' }
  | At & { t: 'hurt'; damage: number; hp: number; why: 'burn' | 'dawn' | 'reflect' | 'splash' }
  | At & { t: 'heal'; amount: number; hp: number }
  | At & { t: 'status'; status: StatusKey; on: boolean }
  | At & { t: 'stand'; why: 'second_wind' | 'last_stand' }
  | At & { t: 'sleep' }
  | At & { t: 'boss'; what: 'split' | 'rewind'; hp: number }
  | { t: 'dawn'; damage: number }
  | { t: 'energy'; gained: number; energy: number }
  | { t: 'draw'; count: number }
  | { t: 'end'; outcome: Outcome };
export type BattleResult = {
  outcome: Outcome; first_clear: boolean;
  rays: { first: number; goal: number; paid: number; owed: number; why: string | null };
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
export const LINE = ['Front', 'Middle', 'Back'] as const satisfies readonly Label[];

export const STATUS_NAMES = {
  burn: 'Burn', jam: 'Jammed', gust: 'Gust', dazzle: 'Dazzled', hop: 'Hop Away', reflect: 'Reflect', cheer: 'Cheer', steady: 'Steady',
} as const satisfies Record<StatusKey, Label>;
export const STATUS_TEXTS = {
  burn: 'Loses 20 health at the end of each round it burns.',
  jam: 'Its next card costs 1 more energy.',
  gust: 'Its next attack this round is 30% weaker.',
  dazzle: 'Its next attack misses.',
  hop: 'The first attack aimed at it this round misses.',
  reflect: 'Sends back 20% of the damage it takes this round.',
  cheer: 'The next ally card this round deals +20%.',
  steady: 'Takes 25% less damage while either guard stands.',
} as const satisfies Record<StatusKey, Label>;

/** Each boss's own rule (crates/market/src/battle/engine.rs Boss). */
export const BOSS_TEXTS = {
  split: 'Two heads: its first attack each round strikes twice.',
  rewind: 'Once, when it first drops under half health, it goes back to the health it had two rounds before.',
  first_checkpoint: 'Takes 25% less damage while either guard stands.',
} as const satisfies Record<BossKey, Label>;

export const SKY_NAMES = {
  clear: 'Clear skies', wind: 'Wind', rain: 'Rain', fog: 'Fog', storm: 'Thunderstorm', snow: 'Snow',
} as const satisfies Record<Weather, Label>;
export const skyName = (sky: Sky): Label => sky.weather === 'clear' && sky.night ? 'Clear night' : SKY_NAMES[sky.weather];

/** Cards each Orien may play only once a round. */
export const ONCE = new Set(['tuck_in', 'glow_up']);
export const MAX_PER_FIGHTER = 4;
export const MAX_BORROWED = 2;

/** How much Dawn takes in round `round` when it starts in round `dawn`. */
export const dawnBite = (round: number, dawn: number) => round < dawn ? 0 : 30 + 15 * (round - dawn);

export const fighterAt = (sides: Fighter[][], side: number, slot: number) =>
  sides[side]?.find(fighter => fighter.slot === slot);

/** The battle as the log has played so far: round, energy and every fighter. */
export type Shown = { round: number; energy: number; sides: Fighter[][] };

/** One event's mark on what is shown. Fighters are copied, never changed in place. */
export function apply(shown: Shown, event: BattleEvent): Shown {
  const change = (side: number, slot: number, update: (fighter: Fighter) => Partial<Fighter>): Shown => ({
    ...shown,
    sides: shown.sides.map((line, s) => s !== side ? line
      : line.map(fighter => fighter.slot === slot ? { ...fighter, ...update(fighter) } : fighter)),
  });
  switch (event.t) {
    case 'round': return { ...shown, round: event.n, energy: event.energy };
    case 'energy': return { ...shown, energy: event.energy };
    case 'shield': return change(event.side, event.slot, () => ({ shield: event.shield }));
    case 'hit': return change(event.side, event.slot, () => ({ hp: event.hp, shield: event.shield }));
    case 'hurt': case 'heal': case 'boss': return change(event.side, event.slot, () => ({ hp: event.hp }));
    case 'stand': return change(event.side, event.slot, fighter => ({ hp: Math.max(1, fighter.hp) }));
    case 'sleep': return change(event.side, event.slot, () => ({ asleep: true, hp: 0, shield: 0, statuses: [] }));
    case 'status': return change(event.side, event.slot, fighter => ({
      statuses: event.on
        ? fighter.statuses.some(s => s.status === event.status) ? fighter.statuses : [...fighter.statuses, { status: event.status }]
        : fighter.statuses.filter(s => s.status !== event.status),
    }));
    default: return shown;
  }
}

/** What each queued card costs, in order, as the Market counts it: a fighter's first card of the round costs what
 *  the hand says (Jam adds 1, Wildcard eyes make it free), its others their card's energy. */
export function costs(queued: HandCard[], energy: (key: string) => number): number[] {
  const seen = new Set<number>();
  return queued.map(card => seen.has(card.slot) ? energy(card.card) : (seen.add(card.slot), card.cost));
}

/** What a card in the hand costs now: queued, its share; not yet, what it would add next. */
export function costNow(card: HandCard, queued: HandCard[], energy: (key: string) => number) {
  const at = queued.findIndex(other => other.uid === card.uid);
  if (at >= 0) return costs(queued, energy)[at]!;
  return queued.some(other => other.slot === card.slot) ? energy(card.card) : card.cost;
}

/** Energy left once the queued cards are paid for. */
export const energyLeft = (total: number, queued: HandCard[], energy: (key: string) => number) =>
  total - costs(queued, energy).reduce((sum, cost) => sum + cost, 0);

/** Why a card in the hand can't be queued now, as a label and its values, or null when it can. */
export function unplayable(card: HandCard, queued: HandCard[], left: number, owner: Fighter | undefined, energy: (key: string) => number):
  { key: Label; values: string[] } | null {
  if (queued.some(other => other.uid === card.uid)) return null;
  if (!owner || owner.asleep) return { key: '{0} is asleep', values: [owner?.name ?? ''] };
  const same = queued.filter(other => other.slot === card.slot);
  if (same.length >= MAX_PER_FIGHTER) return { key: '{0} already plays 4 cards this round', values: [owner.name] };
  if (ONCE.has(card.card) && same.some(other => other.card === card.card)) return { key: 'Once per round', values: [] };
  if (costNow(card, queued, energy) > left) return { key: 'Not enough energy', values: [] };
  return null;
}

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
