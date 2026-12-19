// The adventure "Back Through the Checkpoints" in the offline preview: a
// small stand-in for the Market's battle engine (crates/market/src/battle),
// good enough to play and animate. It follows the Pokémon-style contract
// (orien-battle-game/pokemon-style/contract.md): one Orien per side in the
// arena, one pick a turn (a move 0..3 or a swap 4..6), uses per move, class
// edges, priority, statuses, bosses and Dawn. The rules are close to the real
// ones, not byte for byte.
//
// ?battle=map opens the adventure map, ?battle=fight picks up an unfinished
// battle, ?battle=won starts every battle one turn from a win.

import { looks } from '../features/pets/orien.ts';
import type { Outfit } from '../features/pets/outfits.ts';
import type { BattleResult, BossKey, ClassKey, DayRays, Member, Outcome, Sky, Stats, Trait } from '../features/battle/battle.ts';

// TODO: the shapes below are local copies of the new contract; switch to the
// ones exported by features/battle/battle.ts once those have landed.
export type StatusKey = 'burn' | 'slow' | 'weak' | 'dazzle' | 'dodge' | 'guard' | 'reflect' | 'cheer' | 'charge' | 'crit' | 'steady';
type Look = { kind: 'orien'; seed: number; outfit?: Outfit | null; stage: string; owner?: { name: string; picture?: string | null; look?: null } | null }
  | { kind: 'stray'; seed: number; class: ClassKey; boss: BossKey | null };
export type Card = {
  key: string; part: string; variant: string; class: ClassKey; name: string; power: number; uses: number; priority: number; effect: string;
};
export type Fighter = {
  slot: number; name: string; class: ClassKey; cards: string[]; eyes: string | null; stats: Stats;
  hp: number; max_hp: number; asleep: boolean; statuses: { status: StatusKey; rounds?: number }[];
  boss: BossKey | null; look: Look; active: boolean; uses: number[];
};
export type Orien = Fighter & { id: number; seed: number; stage: string; fed: boolean; outfit?: Outfit | null };
export type Lender = Orien & { owner: { id: number; name: string; picture?: string | null; look?: null }; via: 'crew' | 'district' };
export type MoveView = { i: number; card: string; uses: number; max: number; edge: -1 | 0 | 1; usable: boolean };
export type View = {
  round: number; turn: number; dawn: number; night: boolean; weather: ClassKey | null;
  sides: [Fighter[], Fighter[]]; active: [number, number]; must_swap: boolean; moves: MoveView[]; outcome: Outcome | null;
};
type At = { side: 0 | 1; slot: number };
export type BattleEvent =
  | { t: 'turn'; n: number }
  | { t: 'swap'; side: 0 | 1; slot: number; from: number }
  | At & { t: 'move'; card: string; uses: number }
  | At & { t: 'hit'; from_side: 0 | 1; from_slot: number; card: string; damage: number; hp: number; crit: boolean; edge: -1 | 0 | 1 }
  | At & { t: 'miss'; why: 'dodge' | 'dazzle' }
  | At & { t: 'status'; status: StatusKey; on: boolean }
  | At & { t: 'hurt'; damage: number; hp: number; why: 'burn' | 'dawn' | 'reflect' | 'recoil' }
  | At & { t: 'heal'; amount: number; hp: number }
  | At & { t: 'stand'; why: 'second_wind' }
  | At & { t: 'sleep' }
  | At & { t: 'boss'; what: 'split' | 'rewind'; hp: number }
  | At & { t: 'fail'; why: 'again' }
  | { t: 'dawn'; damage: number }
  | { t: 'end'; outcome: Outcome };
export type BattleResponse = {
  id: number; chapter: number; stage: number; stage_name: string; state: View; log: BattleEvent[]; result: BattleResult | null;
};
export type Stage = {
  n: number; name: string; boss: boolean; open: boolean; cleared: boolean; rewarded: boolean; rays: number; strays: Fighter[];
};
export type Chapter = { n: number; name: string; boss: string; open: boolean; stages: Stage[] };
export type Adventure = {
  chapters: Chapter[]; oriens: Orien[]; lenders: Lender[]; team: Member[];
  rays: DayRays; sky: Sky; cards: Card[]; traits: Trait[]; battle: BattleResponse | null;
};

const param = typeof location === 'undefined' ? '' : new URLSearchParams(location.search).get('battle') ?? '';
const DAWN = 12, LAST_ROUND = 40;

const card = (key: string, part: string, variant: string, cls: ClassKey, name: string, power: number, uses: number,
  priority: number, effect: string): Card => ({ key, part, variant, class: cls, name, power, uses, priority, effect });
export const CARDS: Card[] = [
  card('slipstream', 'ears', 'none', 'storm', 'Slipstream', 45, 10, 1, 'Goes first.'),
  card('pounce', 'ears', 'cat', 'grove', 'Pounce', 65, 8, 0, '+30% damage on a target at full health.'),
  card('hop_away', 'ears', 'bunny', 'grove', 'Hop Away', 0, 4, 3, 'Dodges every attack this turn. Fails if used last turn.'),
  card('static_ping', 'ears', 'antenna', 'storm', 'Static Ping', 55, 10, 0, 'Slows the target: it moves last next turn.'),
  card('ram', 'ears', 'horns', 'ember', 'Ram', 105, 4, 0, 'Recoil: hurts itself for a quarter of the damage it deals.'),
  card('photosynth', 'ears', 'sprout', 'grove', 'Photosynth', 0, 4, 0, 'Heals 40% of its health, 55% in daylight.'),
  card('kindle', 'ears', 'flame', 'ember', 'Kindle', 70, 8, 0, 'Burn: the target loses 8% of its health at the end of each of the next 3 turns.'),
  card('sunburst', 'ears', 'rays', 'solar', 'Sunburst', 85, 6, 0, 'Also clears its own burn.'),
  card('beam', 'mouth', 'smile', 'solar', 'Beam', 70, 8, 0, 'Cheer: its next attack deals +25%.'),
  card('stargaze', 'mouth', 'cat', 'astral', 'Stargaze', 50, 8, 0, 'Insight: its next attack is a sure critical hit.'),
  card('bubble', 'mouth', 'o', 'tidal', 'Bubble', 40, 8, 0, 'Heals 20% of its health.'),
  card('nibble', 'mouth', 'fang', 'ember', 'Nibble', 70, 8, 0, 'Drain: heals half the damage it deals.'),
  card('tuck_in', 'tail', 'none', 'tidal', 'Tuck In', 0, 5, 1, 'Takes half damage this turn. Fails if used last turn.'),
  card('gust', 'tail', 'wisp', 'storm', 'Gust', 50, 10, 0, 'Weakens the target: its next attack deals 30% less.'),
  card('comet_trail', 'tail', 'comet', 'astral', 'Comet Trail', 125, 4, -1, 'Moves last, hits hard.'),
  card('puffball', 'tail', 'fluffy', 'storm', 'Puffball', 0, 6, 0, 'Lull: the target\'s next attack deals 50% less.'),
  card('leaf_blade', 'tail', 'leaf', 'grove', 'Leaf Blade', 70, 8, 0, '+30% damage on a target that is burned or slowed.'),
  card('halo', 'tail', 'ring', 'astral', 'Halo', 0, 4, 0, 'Heals 25% of its health and clears its burn.'),
  card('glow_up', 'mark', 'none', 'solar', 'Glow Up', 0, 5, 0, 'Charge: its next attack deals +60%.'),
  card('ripple', 'mark', 'spots', 'tidal', 'Ripple', 75, 10, 0, 'A reliable hit.'),
  card('belly_bounce', 'mark', 'belly', 'tidal', 'Belly Bounce', 40, 6, 0, 'Sends back half the damage it takes this turn.'),
  card('tiger_rush', 'mark', 'stripes', 'ember', 'Tiger Rush', 110, 4, 0, '+40% damage while it is under half health.'),
  card('dazzle', 'mark', 'freckles', 'solar', 'Dazzle', 40, 6, 0, "Dazzle: the target's next attack misses."),
  card('scuffle', 'none', 'none', 'storm', 'Scuffle', 40, 0, 0, 'Used when every move is out of uses.'),
];
export const TRAITS: Trait[] = [
  { eyes: 'round', name: 'Steady', text: 'Takes 5% less damage.' },
  { eyes: 'sparkle', name: 'Lucky', text: '+10% critical hit chance.' },
  { eyes: 'sleepy', name: 'Second wind', text: 'Survives one knockout with 1 health, once per battle.' },
  { eyes: 'dot', name: 'Focused', text: '+10 Focus.' },
  { eyes: 'happy', name: 'Cheerful', text: 'Allies deal +5% damage while it stands.' },
  { eyes: 'star', name: 'Stargazer', text: '+10% damage at night.' },
  { eyes: 'cyclops', name: 'Sharpshooter', text: "Its attacks can't be dodged, and are never weakened." },
  { eyes: 'mismatch', name: 'Wildcard', text: 'Its first move each battle goes first.' },
];
const byKey = new Map(CARDS.map(c => [c.key, c]));
const SHAPE_CLASS: Record<string, ClassKey> = { orb: 'solar', star: 'astral', bean: 'grove', drop: 'tidal', bun: 'ember', cloud: 'storm' };
const BASE: Record<ClassKey, [number, number, number, number]> = {
  solar: [30, 32, 30, 28], astral: [28, 30, 34, 28], grove: [36, 26, 28, 30],
  tidal: [34, 30, 26, 30], ember: [28, 34, 30, 28], storm: [26, 36, 28, 30],
};
const POINTS: Record<ClassKey, [number, number, number, number]> = {
  solar: [1, 1, 2, 0], astral: [0, 0, 2, 2], grove: [3, 0, 0, 1], tidal: [2, 1, 0, 1], ember: [1, 2, 1, 0], storm: [0, 3, 0, 1],
};
const PAIR: Record<ClassKey, number> = { solar: 0, astral: 0, grove: 1, tidal: 1, ember: 2, storm: 2 };
const edgeOf = (a: ClassKey, d: ClassKey): -1 | 0 | 1 => (PAIR[a] + 1) % 3 === PAIR[d] ? 1 : (PAIR[d] + 1) % 3 === PAIR[a] ? -1 : 0;
const health = (s: Stats) => 150 + s.vigor * 6;
const stats = (cls: ClassKey, cards: string[], eyes: string | null): Stats => {
  const [vigor, speed, spirit, focus] = BASE[cls];
  const s = { vigor, speed, spirit, focus };
  for (const key of cards) {
    const [v, sp, si, f] = POINTS[byKey.get(key)!.class];
    s.vigor += v; s.speed += sp; s.spirit += si; s.focus += f;
  }
  if (eyes === 'dot') s.focus += 10;
  return s;
};
const partCard = (part: string, variant: string) => CARDS.find(c => c.part === part && c.variant === variant)!.key;

function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = a + 0x6D2B79F5 | 0;
    let t = Math.imul(a ^ a >>> 15, 1 | a);
    t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
    return ((t ^ t >>> 14) >>> 0) / 4294967296;
  };
}

type Who = { id: number; name: string; seed: number; stage: string; outfit: Outfit | null; fed: boolean;
  owner?: { id: number; name: string }; via?: 'crew' | 'district' };
function orien(who: Who): Orien | Lender {
  const l = looks(who.seed), cls = SHAPE_CLASS[l.shape]!;
  const cards = [partCard('ears', l.ears), partCard('mouth', l.mouth), partCard('tail', l.tail), partCard('mark', l.mark)];
  const s = stats(cls, cards, l.eyes), hp = health(s);
  const owner = who.owner ? { id: who.owner.id, name: who.owner.name, picture: null, look: null } : undefined;
  const base: Orien = {
    slot: 0, name: who.name, class: cls, cards, eyes: l.eyes, stats: s, hp, max_hp: hp, asleep: false,
    statuses: [], boss: null, active: false, uses: [],
    look: { kind: 'orien', seed: who.seed, outfit: who.outfit, stage: who.stage, owner: owner && { name: owner.name, picture: null, look: null } },
    id: who.id, seed: who.seed, stage: who.stage, fed: who.fed, outfit: who.outfit,
  };
  return owner && who.via ? { ...base, owner, via: who.via } : base;
}

// The Market's map (crates/market/src/battle/strays.rs): every kind of
// Stray, each stage's name and line-up, and how strong they are.
// A boss's lift: how much more health it has than its stage's guards, in percent.
type Kind = [name: string, cls: ClassKey, cards: string[], boss?: BossKey, lift?: number];
const KINDS: Kind[] = [
  ['Glint', 'solar', ['sunburst', 'beam', 'comet_trail', 'dazzle']], ['Gleam', 'solar', ['sunburst', 'beam', 'halo', 'glow_up']],
  ['Flicker', 'solar', ['sunburst', 'beam', 'comet_trail', 'glow_up']], ['Echo', 'astral', ['sunburst', 'stargaze', 'comet_trail', 'dazzle']],
  ['Twinkle', 'astral', ['sunburst', 'stargaze', 'halo', 'glow_up']], ['Mote', 'astral', ['sunburst', 'stargaze', 'comet_trail', 'glow_up']],
  ['Sprig', 'grove', ['pounce', 'bubble', 'leaf_blade', 'ripple']], ['Moss', 'grove', ['photosynth', 'bubble', 'leaf_blade', 'belly_bounce']],
  ['Bud', 'grove', ['hop_away', 'bubble', 'leaf_blade', 'ripple']], ['Drip', 'tidal', ['pounce', 'bubble', 'tuck_in', 'ripple']],
  ['Hush', 'tidal', ['hop_away', 'bubble', 'tuck_in', 'belly_bounce']], ['Puddle', 'tidal', ['photosynth', 'bubble', 'tuck_in', 'ripple']],
  ['Cinder', 'ember', ['kindle', 'nibble', 'gust', 'tiger_rush']], ['Fizz', 'ember', ['ram', 'nibble', 'puffball', 'tiger_rush']],
  ['Smudge', 'ember', ['ram', 'nibble', 'gust', 'tiger_rush']], ['Blip', 'storm', ['slipstream', 'nibble', 'gust', 'tiger_rush']],
  ['Static', 'storm', ['static_ping', 'nibble', 'puffball', 'tiger_rush']], ['Jitter', 'storm', ['slipstream', 'nibble', 'puffball', 'tiger_rush']],
  ['The Split', 'storm', ['static_ping', 'nibble', 'gust', 'tiger_rush'], 'split', 120],
  ['The Rewind', 'astral', ['sunburst', 'stargaze', 'comet_trail', 'glow_up'], 'rewind', 110],
  ['The First Checkpoint', 'solar', ['sunburst', 'beam', 'halo', 'dazzle'], 'first_checkpoint', 170],
];
const MAP: [string, string[]][][] = [
  [
    ['Lighthouse Steps', ['Puddle', 'Twinkle']], ['Fresh Footprints', ['Echo', 'Fizz']], ["The Miners' Hum", ['Cinder', 'Smudge', 'Sprig']],
    ['Lantern Market', ['Flicker', 'Gleam', 'Moss']], ["Yesterday's Echo", ['Echo', 'Glint', 'Sprig']],
    ['Crosswind Relay', ['Hush', 'Jitter', 'Twinkle']], ['Gazette Corner', ['Mote', 'Bud', 'Twinkle']],
    ['Static Meadow', ['Static', 'Moss', 'Glint']], ['The Narrow Hour', ['Blip', 'Drip', 'Mote']],
    ['Where Paths Split', ['Static', 'The Split', 'Puddle']],
  ],
  [
    ['Dust on the Ledger', ['Jitter', 'Smudge', 'Sprig']], ['Hushed Epoch', ['Drip', 'Cinder', 'Sprig']],
    ['Sleeping Validators', ['Glint', 'Gleam', 'Moss']], ['Slow Tide', ['Echo', 'Bud', 'Mote']], ['Still Waters', ['Twinkle', 'Puddle', 'Mote']],
    ['Backwards Breeze', ['Blip', 'Static', 'Twinkle']], ['Forgotten Wallets', ['Bud', 'Flicker', 'Sprig']],
    ['Clockwork Hollow', ['Flicker', 'Echo', 'Mote']], ['The Long Lull', ['Fizz', 'Drip', 'Mote']],
    ['The Looping Hour', ['Hush', 'The Rewind', 'Echo']],
  ],
  [
    ['Thin Signal', ['Cinder', 'Flicker', 'Moss']], ['Old Starlight', ['Fizz', 'Smudge', 'Echo']], ['Seed Fields', ['Gleam', 'Smudge', 'Sprig']],
    ['Edge of the Map', ['Fizz', 'Jitter', 'Mote']], ['The Quiet Before', ['Hush', 'Drip', 'Gleam']],
    ["First Miners' Camp", ['Blip', 'Fizz', 'Twinkle']], ['Early Lights', ['Static', 'Sprig', 'Gleam']],
    ['Unwritten Pages', ['Flicker', 'Moss', 'Glint']], ['Launch Eve', ['Bud', 'Smudge', 'Twinkle']],
    ['Launch Day', ['Fizz', 'The First Checkpoint', 'Moss']],
  ],
];
const STRENGTH = [
  [42, 42, 43, 43, 44, 44, 45, 45, 46, 46], [46, 46, 47, 47, 47, 48, 48, 48, 49, 49], [48, 48, 49, 49, 49, 50, 50, 50, 51, 51],
];
const CHAPTERS: [string, string][] = [
  ['Recent checkpoints', 'The Split'], ['The quiet epochs', 'The Rewind'], ['Toward launch day', 'The First Checkpoint'],
];

function strays(chapter: number, n: number): Fighter[] {
  const [, line] = MAP[chapter - 1]![n - 1]!;
  return line.map((name, slot) => {
    const [, cls, cards, boss = null, lift = 100] = KINDS.find(k => k[0] === name)!;
    const s = stats(cls, cards, null), pct = STRENGTH[chapter - 1]![n - 1]! * lift / 100;
    const hp = Math.max(1, Math.floor(health(s) * pct / 70)), seed = (chapter * 7919 + n * 131 + slot * 17) * 2654435761 >>> 0;
    return { slot, name, class: cls, cards: [...cards], eyes: null, stats: s, hp, max_hp: hp, asleep: false, statuses: [],
      boss, active: false, uses: [], look: { kind: 'stray', seed, class: cls, boss } };
  });
}

// What the engine tracks for each fighter beyond what the view shows.
type Extra = { uses: number[]; last: string | null; wild: boolean; wind: boolean; weak: number; slowTurn: number; dmg: number };
type Live = {
  response: BattleResponse; rng: () => number; extra: [Extra[], Extra[]]; hist: number[][]; rewound: boolean;
};
const HEALS: Record<string, number> = { photosynth: .4, bubble: .2, halo: .25 };

export function sampleAdventure(me: { id: number; name: string }, mine: { seed: number; stage: string; name: string; outfit: () => Outfit | null }) {
  const oriens = [orien({ id: me.id, name: mine.name, seed: mine.seed, stage: mine.stage, outfit: mine.outfit(), fed: true })] as Orien[];
  const lenders = [
    orien({ id: 2, name: 'Moss', seed: 2, stage: 'Regular', outfit: { face: 'face-glasses', neck: 'neck-bow' }, fed: true, owner: { id: 2, name: 'mira' }, via: 'crew' }),
    orien({ id: 3, name: 'Lulu', seed: 3, stage: 'Regular', outfit: { hat: 'hat-wizard', neck: 'neck-pendant' }, fed: true, owner: { id: 3, name: 'alex_m' }, via: 'district' }),
    orien({ id: 7, name: 'Nori', seed: 7, stage: 'Regular', outfit: { neck: 'neck-pearls', back: 'back-feathers' }, fed: false, owner: { id: 7, name: 'liam' }, via: 'district' }),
    orien({ id: 110, name: 'Taro', seed: 10, stage: 'Legend', outfit: { face: 'face-shades', neck: 'neck-medal' }, fed: true, owner: { id: 110, name: 'neighbor_10' }, via: 'district' }),
  ] as Lender[];
  // Chapter 1 calmed, chapter 2 up to stage 4, chapter 3 still ahead.
  const chapters: Chapter[] = CHAPTERS.map(([name, boss], c) => ({
    n: c + 1, name, boss, open: c < 2,
    stages: MAP[c]!.map(([stage], i) => {
      const cleared = c === 0 || (c === 1 && i < 3);
      return { n: i + 1, name: stage, boss: i === 9, open: c === 0 || (c === 1 && i < 4), cleared, rewarded: cleared,
        rays: i === 9 ? 20 : 3, strays: strays(c + 1, i + 1) };
    }),
  }));
  const state: Adventure = {
    chapters, oriens, lenders, team: [{ id: 2, borrowed: true }, { id: me.id, borrowed: false }, { id: 3, borrowed: true }],
    rays: { today: 6, cap: 20, owed: 0, wins: 1, goal: 3, goal_rays: 10, goal_paid: false, earning: true, why: null },
    sky: { weather: 'clear', night: false, boost: 'solar' }, cards: CARDS, traits: TRAITS, battle: null,
  };
  const battles = new Map<number, Live>();
  let nextId = 7;

  const wait = <T,>(value: T) => new Promise<T>(done => setTimeout(() => done(value), 380));
  const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value));
  const standing = (side: Fighter[]) => side.filter(f => !f.asleep);
  const has = (f: Fighter, key: StatusKey) => f.statuses.some(s => s.status === key);

  // Mirrors the engine's bookkeeping into the view: who is in the arena, own uses and the lead's four moves.
  function refresh(live: Live) {
    const view = live.response.state, [mineSide, foeSide] = view.sides;
    for (const [s, line] of [mineSide, foeSide].entries()) for (const f of line) {
      f.active = view.active[s as 0 | 1] === f.slot;
      f.uses = s === 0 ? [...live.extra[0][f.slot]!.uses] : [];
    }
    const lead = mineSide[view.active[0]]!, ex = live.extra[0][lead.slot]!, foe = foeSide[view.active[1]]!;
    const allOut = ex.uses.every(u => u <= 0);
    view.moves = lead.cards.map((key, i) => ({
      i, card: key, uses: ex.uses[i]!, max: byKey.get(key)!.uses,
      edge: edgeOf(byKey.get(key)!.class, foe.class),
      usable: !view.outcome && !view.must_swap && !lead.asleep && (ex.uses[i]! > 0 || (allOut && i === 0)),
    }));
    if (view.outcome) view.moves.forEach(m => { m.usable = false; });
  }

  function start(chapter: number, n: number, team: Member[]): BattleResponse {
    const stage = chapters[chapter - 1]?.stages[n - 1];
    if (!stage) throw 'There is no such stage.';
    if (!stage.open) throw n === 1 ? "Calm the previous chapter's boss to open this one." : 'Clear the stage before this one first.';
    if (!team.length || team.length > 3) throw 'Pick one to three Oriens for your team.';
    if (!team.some(m => !m.borrowed)) throw 'Bring at least one Orien of your own.';
    const side = team.map((m, slot): Fighter => {
      const found = m.borrowed ? lenders.find(l => l.id === m.id) : oriens.find(o => o.id === m.id);
      if (!found) throw m.borrowed ? 'You can only borrow Oriens from your crew or your district.' : "That Orien isn't yours.";
      const f = clone(found);
      return { slot, name: f.name, class: f.class, cards: f.cards, eyes: f.eyes, stats: f.stats, hp: f.max_hp, max_hp: f.max_hp,
        asleep: false, statuses: [], boss: null, active: false, uses: [], look: f.look };
    });
    const foes = clone(stage.strays);
    if (param === 'won') for (const foe of foes) foe.hp = Math.min(foe.hp, 20);
    const id = nextId++;
    const extra = (line: Fighter[], dmg: number) => line.map((f): Extra => ({ uses: f.cards.map(k => byKey.get(k)!.uses), last: null,
      wild: false, wind: false, weak: 1, slowTurn: 0, dmg }));
    const view: View = {
      round: 1, turn: 1, dawn: DAWN, night: state.sky.night, weather: state.sky.boost,
      sides: [side, foes], active: [0, 0], must_swap: false, moves: [], outcome: null,
    };
    const live: Live = {
      response: { id, chapter, stage: n, stage_name: stage.name, state: view, log: [], result: null },
      rng: rng(id * 7919), extra: [extra(side, 100), extra(foes, 50)], hist: [], rewound: false,
    };
    steady(view);
    refresh(live);
    battles.set(id, live);
    state.team = team;
    state.battle = live.response;
    return clone(live.response);
  }
  // The First Checkpoint takes less damage while another of its team stands.
  function steady(view: View) {
    for (const f of view.sides[1]) if (f.boss === 'first_checkpoint') {
      const on = !f.asleep && standing(view.sides[1]).length > 1;
      f.statuses = f.statuses.filter(s => s.status !== 'steady');
      if (on) f.statuses.push({ status: 'steady' });
    }
  }

  function round(live: Live, picks: number[]): BattleEvent[] {
    const view = live.response.state, r = live.rng, log: BattleEvent[] = [];
    const [mine, foes] = view.sides, sides = view.sides;
    if (view.outcome) throw 'This battle is over.';
    if (picks.length !== 1 || !Number.isInteger(picks[0])) throw 'Pick one move, or one Orien to swap in.';
    const pick = picks[0]!;
    if (pick < 0 || pick > 6) throw 'Pick one move, or one Orien to swap in.';
    const fighter = (side: 0 | 1) => sides[side][view.active[side]]!;
    const extra = (side: 0 | 1, slot = view.active[side]) => live.extra[side][slot]!;
    const swapping = pick >= 4;
    if (view.must_swap && !swapping) throw 'Your Orien fell asleep. Pick one to swap in.';
    if (swapping) {
      const to = mine[pick - 4];
      if (!to || to.asleep) throw "That Orien can't fight.";
      if (to.slot === view.active[0]) throw 'That Orien is already in the arena.';
    }
    const lex = extra(0), allOut = lex.uses.every(u => u <= 0);
    if (!swapping && (allOut ? pick !== 0 : lex.uses[pick]! <= 0)) throw 'No uses left for that move.';

    const status = has;
    const setStatus = (f: Fighter, side: 0 | 1, key: StatusKey, on: boolean, rounds?: number) => {
      const had = status(f, key);
      if (on && had) { if (rounds) f.statuses.find(s => s.status === key)!.rounds = rounds; return; }
      if (!on && !had) return;
      f.statuses = on ? [...f.statuses, rounds ? { status: key, rounds } : { status: key }] : f.statuses.filter(s => s.status !== key);
      log.push({ t: 'status', side, slot: f.slot, status: key, on });
    };
    const doSwap = (side: 0 | 1, slot: number) => {
      const from = view.active[side];
      view.active[side] = slot;
      log.push({ t: 'swap', side, slot, from });
    };
    const over = () => !standing(mine).length || !standing(foes).length;
    function knock(f: Fighter, side: 0 | 1) {
      if (f.hp > 0) return;
      const ex = extra(side, f.slot);
      if (f.eyes === 'sleepy' && !ex.wind) {
        ex.wind = true;
        f.hp = 1;
        log.push({ t: 'stand', side, slot: f.slot, why: 'second_wind' });
        return;
      }
      f.hp = 0; f.asleep = true; f.statuses = [];
      log.push({ t: 'sleep', side, slot: f.slot });
      steady(view);
    }
    const heal = (f: Fighter, side: 0 | 1, amount: number) => {
      const got = Math.min(Math.max(0, Math.round(amount)), f.max_hp - f.hp);
      if (got <= 0) return;
      f.hp += got;
      log.push({ t: 'heal', side, slot: f.slot, amount: got, hp: f.hp });
    };

    // A forced swap is free: the computer does nothing and the turn does not move on.
    if (view.must_swap) {
      doSwap(0, pick - 4);
      view.must_swap = false;
      view.round += 1;
      refresh(live);
      return log;
    }

    // The computer picks: expected damage with a blur, heals when low, swaps rarely when out-matched.
    function think(): number {
      const a = fighter(1), p = fighter(0), ex = extra(1);
      const open = [0, 1, 2, 3].filter(i => ex.uses[i]! > 0 && !((a.cards[i] === 'hop_away' || a.cards[i] === 'tuck_in') && ex.last === a.cards[i]));
      if (!open.length) return 0;
      const heal = open.find(i => HEALS[a.cards[i]!] && a.hp < a.max_hp);
      if (heal !== undefined && a.hp < a.max_hp * .4 && r() < .8) return heal;
      const attacks = open.filter(i => byKey.get(a.cards[i]!)!.power > 0);
      if (attacks.length && attacks.every(i => edgeOf(byKey.get(a.cards[i]!)!.class, p.class) < 0) && edgeOf(p.class, a.class) > 0 && r() < .3) {
        const bench = standing(foes).find(f => f.slot !== a.slot && edgeOf(f.class, p.class) >= 0);
        if (bench) return 4 + bench.slot;
      }
      let best = open[0]!, top = -1;
      for (const i of open) {
        const c = byKey.get(a.cards[i]!)!;
        let score: number;
        if (c.power > 0) {
          const e = edgeOf(c.class, p.class);
          score = Math.min(p.hp, c.power * (e > 0 ? 1.5 : e < 0 ? .65 : 1) * (c.class === a.class ? 1.2 : 1));
          if (HEALS[c.key]) score = a.hp < a.max_hp * .6 ? score * 1.4 : score;
        } else if (HEALS[c.key]) score = a.hp < a.max_hp * .6 ? 60 : 4;
        else if (c.key === 'hop_away' || c.key === 'tuck_in') score = r() < .25 ? 90 : 5;
        else score = 35;
        score *= .8 + r() * .4;
        if (score > top) { top = score; best = i; }
      }
      return best;
    }
    const foePick = think();

    log.push({ t: 'turn', n: view.turn });
    if (swapping) doSwap(0, pick - 4);
    if (foePick >= 4) doSwap(1, foePick - 4);

    // The moves, in priority order: priority, then Speed, then Spirit, then the seed.
    type Move = { side: 0 | 1; slot: number; key: string; index: number; order: number; wild: boolean };
    const queue: Move[] = [];
    const add = (side: 0 | 1, index: number) => {
      const f = fighter(side), ex = extra(side), none = ex.uses.every(u => u <= 0);
      const key = none ? 'scuffle' : f.cards[index]!;
      queue.push({ side, slot: f.slot, key, index: none ? -1 : index, order: r(), wild: f.eyes === 'mismatch' && !ex.wild });
    };
    if (!swapping) add(0, pick);
    if (foePick < 4) add(1, foePick);
    const priority = (m: Move) => {
      const f = sides[m.side][m.slot]!, ex = extra(m.side, m.slot);
      return byKey.get(m.key)!.priority + (status(f, 'slow') && ex.slowTurn < view.turn ? -1 : 0) + (m.wild ? 1 : 0);
    };
    queue.sort((a, b) => priority(b) - priority(a) || sides[b.side][b.slot]!.stats.speed - sides[a.side][a.slot]!.stats.speed
      || sides[b.side][b.slot]!.stats.spirit - sides[a.side][a.slot]!.stats.spirit || a.order - b.order);
    const heldBy: Record<number, string | null> = { 0: null, 1: null };

    function strike(f: Fighter, side: 0 | 1, t: Fighter, tside: 0 | 1, c: Card, pct: number): number {
      const ex = extra(side, f.slot);
      const cls = c.key === 'scuffle' ? f.class : c.class, edge = edgeOf(cls, t.class);
      const crit = status(f, 'crit') || r() < f.stats.spirit / 400 + (f.eyes === 'sparkle' ? .1 : 0);
      let m = c.power * (1 + f.stats.focus / 400) * (edge > 0 ? 1.5 : edge < 0 ? .65 : 1) * (cls === f.class ? 1.2 : 1);
      m *= ex.dmg / 100;
      if (view.weather === cls) m *= 1.05;
      if (f.eyes === 'star' && view.night) m *= 1.1;
      m *= 1 + .05 * standing(sides[side]).filter(o => o.slot !== f.slot && o.eyes === 'happy').length;
      if (status(f, 'cheer')) { m *= 1.25; setStatus(f, side, 'cheer', false); }
      if (status(f, 'charge')) { m *= 1.6; setStatus(f, side, 'charge', false); }
      if (status(f, 'weak')) { if (f.eyes !== 'cyclops') m *= ex.weak; setStatus(f, side, 'weak', false); }
      if (status(f, 'crit')) setStatus(f, side, 'crit', false);
      if (crit) m *= 1.5;
      if (status(t, 'guard')) m *= .5;
      if (t.eyes === 'round') m *= .95;
      if (t.boss === 'first_checkpoint' && standing(sides[tside]).length > 1) m *= .75;
      if (c.key === 'pounce' && t.hp === t.max_hp) m *= 1.3;
      if (c.key === 'leaf_blade' && (status(t, 'burn') || status(t, 'slow'))) m *= 1.3;
      if (c.key === 'tiger_rush' && f.hp < f.max_hp / 2) m *= 1.4;
      const damage = Math.max(1, Math.round(m * pct / 100)), dealt = Math.min(damage, t.hp);
      t.hp = Math.max(0, t.hp - damage);
      log.push({ t: 'hit', side: tside, slot: t.slot, from_side: side, from_slot: f.slot, card: c.key, damage, hp: t.hp, crit, edge });
      if (status(t, 'reflect')) {
        const back = Math.max(1, Math.round(damage / 2));
        f.hp = Math.max(0, f.hp - back);
        log.push({ t: 'hurt', side, slot: f.slot, damage: back, hp: f.hp, why: 'reflect' });
      }
      if (c.key === 'nibble') heal(f, side, dealt / 2);
      if (c.key === 'ram') {
        const back = Math.max(1, Math.floor(dealt / 4));
        f.hp = Math.max(0, f.hp - back);
        log.push({ t: 'hurt', side, slot: f.slot, damage: back, hp: f.hp, why: 'recoil' });
      }
      if (t.boss === 'rewind' && !live.rewound && t.hp > 0 && t.hp < t.max_hp / 2) {
        live.rewound = true;
        t.hp = Math.min(t.max_hp, Math.max(t.hp, live.hist.at(-2)?.[t.slot] ?? t.max_hp));
        log.push({ t: 'boss', side: tside, slot: t.slot, what: 'rewind', hp: t.hp });
      }
      return damage;
    }

    for (const m of queue) {
      if (over()) break;
      const f = sides[m.side][m.slot]!;
      if (f.asleep || view.active[m.side] !== f.slot) continue;
      const t = fighter(m.side ? 0 : 1), tside: 0 | 1 = m.side ? 0 : 1;
      if (t.asleep) continue;
      const c = byKey.get(m.key)!, ex = extra(m.side, f.slot);
      if (m.index >= 0) ex.uses[m.index] = ex.uses[m.index]! - 1;
      if (m.wild) ex.wild = true;
      log.push({ t: 'move', side: m.side, slot: f.slot, card: m.key, uses: m.side === 0 ? (m.index >= 0 ? ex.uses[m.index]! : 0) : -1 });
      if ((m.key === 'hop_away' || m.key === 'tuck_in') && ex.last === m.key) {
        log.push({ t: 'fail', side: m.side, slot: f.slot, why: 'again' });
        continue;
      }
      heldBy[m.side] = m.key;
      // Moves that work on the user first.
      if (m.key === 'hop_away') setStatus(f, m.side, 'dodge', true);
      if (m.key === 'tuck_in') setStatus(f, m.side, 'guard', true);
      if (m.key === 'belly_bounce') setStatus(f, m.side, 'reflect', true);
      if (m.key === 'beam') setStatus(f, m.side, 'cheer', true);
      if (m.key === 'stargaze') setStatus(f, m.side, 'crit', true);
      if (m.key === 'glow_up') setStatus(f, m.side, 'charge', true);
      if (HEALS[m.key]) heal(f, m.side, f.max_hp * (m.key === 'photosynth' && !view.night ? .55 : HEALS[m.key]!));
      if (m.key === 'halo') setStatus(f, m.side, 'burn', false);
      if (m.key === 'puffball') { setStatus(t, tside, 'weak', true); extra(tside, t.slot).weak = .5; }
      if (!c.power) continue;
      if (status(f, 'dazzle')) {
        setStatus(f, m.side, 'dazzle', false);
        log.push({ t: 'miss', side: m.side, slot: f.slot, why: 'dazzle' });
        continue;
      }
      if (status(t, 'dodge') && f.eyes !== 'cyclops') {
        log.push({ t: 'miss', side: m.side, slot: f.slot, why: 'dodge' });
        continue;
      }
      const strikes = m.side === 1 && f.boss === 'split' ? 2 : 1;
      if (strikes === 2) log.push({ t: 'boss', side: m.side, slot: f.slot, what: 'split', hp: f.hp });
      let hit = false;
      for (let s = 0; s < strikes && !t.asleep; s++) {
        hit = true;
        strike(f, m.side, t, tside, c, strikes === 2 ? 60 : 100);
        knock(t, tside);
        knock(f, m.side);
        if (f.asleep) break;
      }
      if (!hit) continue;
      if (!t.asleep) {
        if (m.key === 'kindle') setStatus(t, tside, 'burn', true, 3);
        if (m.key === 'static_ping') { setStatus(t, tside, 'slow', true); extra(tside, t.slot).slowTurn = view.turn; }
        if (m.key === 'gust') { setStatus(t, tside, 'weak', true); extra(tside, t.slot).weak = .7; }
        if (m.key === 'dazzle') setStatus(t, tside, 'dazzle', true);
      }
      if (m.key === 'sunburst') setStatus(f, m.side, 'burn', false);
    }

    // The end of the turn: burns, then Dawn, then this turn's tricks wear off.
    if (!over()) {
      for (const side of [0, 1] as const) {
        const f = fighter(side);
        const burn = f.statuses.find(s => s.status === 'burn');
        if (f.asleep || !burn) continue;
        const damage = Math.max(1, Math.round(f.max_hp * .08));
        f.hp = Math.max(0, f.hp - damage);
        log.push({ t: 'hurt', side, slot: f.slot, damage, hp: f.hp, why: 'burn' });
        burn.rounds = (burn.rounds ?? 1) - 1;
        if (burn.rounds <= 0) setStatus(f, side, 'burn', false);
        knock(f, side);
      }
    }
    if (!over() && view.turn >= view.dawn) {
      const bite = 30 + 15 * (view.turn - view.dawn);
      log.push({ t: 'dawn', damage: bite });
      for (const side of [0, 1] as const) for (const f of standing(sides[side])) {
        f.hp = Math.max(0, f.hp - bite);
        log.push({ t: 'hurt', side, slot: f.slot, damage: bite, hp: f.hp, why: 'dawn' });
        knock(f, side);
      }
    }
    for (const side of [0, 1] as const) for (const f of sides[side]) {
      if (f.asleep) continue;
      for (const key of ['dodge', 'guard', 'reflect'] as const) setStatus(f, side, key, false);
      if (status(f, 'slow') && extra(side, f.slot).slowTurn < view.turn) setStatus(f, side, 'slow', false);
    }
    for (const side of [0, 1] as const) extra(side).last = heldBy[side] ?? null;
    live.hist.push(foes.map(f => f.hp));
    steady(view);
    if (over() || view.turn >= LAST_ROUND) {
      const outcome: Outcome = !standing(mine).length || standing(foes).length ? 'lost' : 'won';
      log.push({ t: 'end', outcome });
      finish(live, outcome);
      return log;
    }
    // The computer sends out its next Orien itself; you pick yours.
    if (fighter(1).asleep) {
      const bench = standing(foes), from = view.active[1];
      const next = bench.find(f => edgeOf(f.class, fighter(0).class) > 0) ?? bench[0]!;
      view.active[1] = next.slot;
      log.push({ t: 'swap', side: 1, slot: next.slot, from });
      extra(1).last = null;
    }
    if (fighter(0).asleep) view.must_swap = true;
    view.turn += 1;
    view.round += 1;
    refresh(live);
    return log;
  }

  function finish(live: Live, outcome: 'won' | 'lost') {
    const response = live.response, view = response.state;
    view.outcome = outcome;
    view.must_swap = false;
    refresh(live);
    const stage = chapters[response.chapter - 1]!.stages[response.stage - 1]!;
    const rays = state.rays;
    let first = 0, goal = 0;
    const firstClear = outcome === 'won' && !stage.cleared;
    if (outcome === 'won') {
      if (!stage.rewarded && rays.earning) { first = stage.rays; stage.rewarded = true; }
      stage.cleared = true;
      rays.wins += 1;
      if (rays.wins >= rays.goal && !rays.goal_paid && rays.earning) { goal = rays.goal_rays; rays.goal_paid = true; }
    }
    const room = Math.max(0, rays.cap - rays.today), paid = Math.min(room, first + goal), owed = first + goal - paid;
    rays.today += paid;
    rays.owed += owed;
    // The next stage opens, and after a boss the next chapter.
    let next: BattleResult['next'] = null;
    if (outcome === 'won') {
      const following = chapters[response.chapter - 1]!.stages[response.stage], after = chapters[response.chapter];
      if (following) {
        following.open = true;
        next = { chapter: response.chapter, stage: following.n };
      } else if (after) {
        after.open = true;
        after.stages[0]!.open = true;
        next = { chapter: after.n, stage: 1 };
      }
    }
    response.result = { outcome, first_clear: firstClear, rays: { first, goal, paid, owed: rays.owed, why: rays.earning ? rays.owed > 0 ? "That's today's 20 Rays from battles. The rest comes on a later day." : null : rays.why }, next };
    state.battle = null;
  }

  return {
    adventure(): Promise<Adventure> {
      if (param === 'fight' && !state.battle && !battles.size) {
        const fight = start(2, 4, state.team);
        const live = battles.get(fight.id)!;
        try {
          for (let i = 0; i < 2 && !live.response.state.outcome; i++) {
            const view = live.response.state;
            const move = view.moves.find(m => m.usable)?.i ?? 0;
            round(live, [view.must_swap ? 4 + view.sides[0].findIndex(f => !f.asleep) : move]);
          }
        } catch { /* a preview that cannot play two turns just opens at the start */ }
        live.response.log = [];
      }
      // The Market pays what it owes when the adventure opens while you can earn.
      return wait(clone({ ...state, battle: state.battle && { ...state.battle, log: [] } }));
    },
    start(chapter: number, stage: number, team: Member[]) {
      return wait(start(chapter, stage, team));
    },
    round(id: number, number: number, picks: number[]) {
      const live = battles.get(id);
      if (!live) return Promise.reject('not-found');
      if (live.response.result) return Promise.reject('This battle is over.');
      if (number !== live.response.state.round) return Promise.reject('That turn was already played. Open the battle again to carry on.');
      try {
        live.response.log = round(live, picks);
      } catch (error) { return Promise.reject(error); }
      return wait(clone(live.response));
    },
    leave(id: number) {
      const live = battles.get(id);
      if (!live) return Promise.reject('not-found');
      if (live.response.result) return wait(clone({ ...live.response, log: [] }));
      live.response.log = [{ t: 'end', outcome: 'lost' }];
      finish(live, 'lost');
      return wait(clone(live.response));
    },
    battle(id: number) {
      const live = battles.get(id);
      if (!live) return Promise.reject('not-found');
      return wait(clone({ ...live.response, log: [] }));
    },
  };
}
