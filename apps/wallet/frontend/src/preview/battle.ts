// The adventure "Back Through the Checkpoints" in the offline preview: a
// small stand-in for the Market's battle engine (crates/market/src/battle),
// good enough to play and animate. Cards, traits and stats copy cards.rs;
// the rules are close to the real ones, not exact.
//
// ?battle=map opens the adventure map, ?battle=fight picks up an unfinished
// battle, ?battle=won starts every battle one round from a win.

import { looks } from '../features/pets/orien.ts';
import type { Outfit } from '../features/pets/outfits.ts';
import type {
  Adventure, BattleEvent, BattleResponse, BattleResult, BossKey, Card, ClassKey, Fighter, HandCard, Lender, Member,
  Orien, Stats, StatusKey, Trait, View,
} from '../features/battle/battle.ts';

const param = typeof location === 'undefined' ? '' : new URLSearchParams(location.search).get('battle') ?? '';

const card = (key: string, part: string, variant: string, cls: ClassKey, name: string, energy: number, attack: number,
  shield: number, effect: string): Card => ({ key, part, variant, class: cls, name, energy, attack, shield, effect });
export const CARDS: Card[] = [
  card('slipstream', 'ears', 'none', 'storm', 'Slipstream', 1, 40, 0, 'Acts first this round.'),
  card('pounce', 'ears', 'cat', 'grove', 'Pounce', 1, 60, 20, '+20% damage on a target at full health.'),
  card('hop_away', 'ears', 'bunny', 'grove', 'Hop Away', 1, 0, 60, 'The first attack aimed at this Orien this round misses.'),
  card('static_ping', 'ears', 'antenna', 'storm', 'Static Ping', 1, 50, 0, 'Jams the target: its next card costs 1 more energy.'),
  card('ram', 'ears', 'horns', 'ember', 'Ram', 2, 120, 20, "Ignores half the target's shield."),
  card('photosynth', 'ears', 'sprout', 'grove', 'Photosynth', 1, 0, 40, 'Heals 50, or 80 in daylight.'),
  card('kindle', 'ears', 'flame', 'ember', 'Kindle', 2, 90, 0, 'Burn: 20 damage at the end of the next 2 rounds.'),
  card('sunburst', 'ears', 'rays', 'solar', 'Sunburst', 2, 70, 0, 'Hits every enemy.'),
  card('beam', 'mouth', 'smile', 'solar', 'Beam', 1, 70, 30, 'Cheer: the next ally card this round deals +20%.'),
  card('stargaze', 'mouth', 'cat', 'astral', 'Stargaze', 1, 50, 30, 'Draw 1 card.'),
  card('bubble', 'mouth', 'o', 'tidal', 'Bubble', 1, 30, 60, 'Its shield goes to the weakest ally.'),
  card('nibble', 'mouth', 'fang', 'ember', 'Nibble', 1, 80, 0, 'Heals this Orien by half the damage dealt.'),
  card('tuck_in', 'tail', 'none', 'tidal', 'Tuck In', 0, 0, 40, 'Free shield, once per round.'),
  card('gust', 'tail', 'wisp', 'storm', 'Gust', 1, 50, 0, "The target's next attack this round is 30% weaker."),
  card('comet_trail', 'tail', 'comet', 'astral', 'Comet Trail', 2, 110, 0, 'Hits the back of the line first.'),
  card('puffball', 'tail', 'fluffy', 'storm', 'Puffball', 1, 0, 90, 'Big shield.'),
  card('leaf_blade', 'tail', 'leaf', 'grove', 'Leaf Blade', 1, 70, 10, '+40 if another Grove card was played this round.'),
  card('halo', 'tail', 'ring', 'astral', 'Halo', 2, 0, 60, 'Shields the whole team.'),
  card('glow_up', 'mark', 'none', 'solar', 'Glow Up', 0, 0, 0, 'Gain 1 energy (once per round).'),
  card('ripple', 'mark', 'spots', 'tidal', 'Ripple', 1, 60, 20, 'Splashes 20 onto the enemy beside the target.'),
  card('belly_bounce', 'mark', 'belly', 'tidal', 'Belly Bounce', 1, 40, 50, 'Reflects 20% of damage taken this round.'),
  card('tiger_rush', 'mark', 'stripes', 'ember', 'Tiger Rush', 2, 130, 0, '+40% damage while this Orien is under half health.'),
  card('dazzle', 'mark', 'freckles', 'solar', 'Dazzle', 1, 40, 0, "Dazzled: the target's next attack misses."),
];
export const TRAITS: Trait[] = [
  { eyes: 'round', name: 'Steady', text: '+5% shield.' },
  { eyes: 'sparkle', name: 'Lucky', text: '+10% critical hit chance.' },
  { eyes: 'sleepy', name: 'Second wind', text: 'Survives one knockout with 1 health, once per battle.' },
  { eyes: 'dot', name: 'Focused', text: '+10 Focus.' },
  { eyes: 'happy', name: 'Cheerful', text: 'Allies deal +5% damage while it stands.' },
  { eyes: 'star', name: 'Stargazer', text: '+10% damage at night.' },
  { eyes: 'cyclops', name: 'Sharpshooter', text: 'Ignores 20% of shields.' },
  { eyes: 'mismatch', name: 'Wildcard', text: 'Its first card each battle costs 0 energy.' },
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
const edgeOf = (a: ClassKey, d: ClassKey) => (PAIR[a] + 1) % 3 === PAIR[d] ? 1 : (PAIR[d] + 1) % 3 === PAIR[a] ? -1 : 0;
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
    slot: 0, name: who.name, class: cls, cards, eyes: l.eyes, stats: s, hp, max_hp: hp, shield: 0, asleep: false,
    statuses: [], boss: null,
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
  ['The Split', 'storm', ['static_ping', 'nibble', 'gust', 'tiger_rush'], 'split', 170],
  ['The Rewind', 'astral', ['sunburst', 'stargaze', 'comet_trail', 'glow_up'], 'rewind', 170],
  ['The First Checkpoint', 'solar', ['sunburst', 'beam', 'halo', 'dazzle'], 'first_checkpoint', 170],
];
const MAP: [string, string[]][][] = [
  [
    ['Lighthouse Steps', ['Blip', 'Drip']], ['Fresh Footprints', ['Sprig', 'Glint']], ['Crosswind Relay', ['Jitter', 'Blip', 'Drip']],
    ["Yesterday's Echo", ['Hush', 'Moss', 'Echo']], ["The Miners' Hum", ['Cinder', 'Echo', 'Puddle']],
    ['Lantern Market', ['Moss', 'Sprig', 'Jitter']], ['Static Meadow', ['Static', 'Twinkle', 'Sprig']], ['Gazette Corner', ['Fizz', 'Gleam', 'Drip']],
    ['The Narrow Hour', ['Drip', 'Hush', 'Glint']], ['Where Paths Split', ['Jitter', 'The Split', 'Cinder']],
  ],
  [
    ['Dust on the Ledger', ['Mote', 'Echo', 'Sprig']], ['Hushed Epoch', ['Static', 'Glint', 'Hush']],
    ['Sleeping Validators', ['Static', 'Moss', 'Twinkle']], ['Slow Tide', ['Fizz', 'Twinkle', 'Drip']],
    ['Backwards Breeze', ['Static', 'Sprig', 'Mote']], ['Forgotten Wallets', ['Cinder', 'Flicker', 'Bud']],
    ['The Long Lull', ['Hush', 'Cinder', 'Twinkle']], ['Clockwork Hollow', ['Puddle', 'Smudge', 'Mote']],
    ['Mossy Hashes', ['Bud', 'Static', 'Gleam']], ['The Looping Hour', ['Hush', 'The Rewind', 'Echo']],
  ],
  [
    ['Thin Signal', ['Jitter', 'Echo', 'Puddle']], ['Old Starlight', ['Smudge', 'Echo', 'Puddle']], ['Seed Fields', ['Static', 'Blip', 'Echo']],
    ['Edge of the Map', ['Fizz', 'Smudge', 'Moss']], ['The Quiet Before', ['Smudge', 'Glint', 'Drip']],
    ["First Miners' Camp", ['Glint', 'Gleam', 'Drip']], ['Early Lights', ['Moss', 'Sprig', 'Blip']],
    ['Unwritten Pages', ['Bud', 'Puddle', 'Flicker']], ['Launch Eve', ['Cinder', 'Flicker', 'Bud']],
    ['Launch Day', ['Fizz', 'The First Checkpoint', 'Moss']],
  ],
];
const STRENGTH = [
  [55, 60, 55, 60, 64, 68, 72, 76, 80, 80], [84, 87, 90, 93, 96, 99, 102, 105, 108, 104], [110, 113, 116, 119, 122, 125, 128, 131, 134, 128],
];
const CHAPTERS: [string, string][] = [
  ['Recent checkpoints', 'The Split'], ['The quiet epochs', 'The Rewind'], ['Toward launch day', 'The First Checkpoint'],
];

function strays(chapter: number, n: number): Fighter[] {
  const [, line] = MAP[chapter - 1]![n - 1]!;
  return line.map((name, slot) => {
    const [, cls, cards, boss = null, lift = 100] = KINDS.find(k => k[0] === name)!;
    const s = stats(cls, cards, null), pct = STRENGTH[chapter - 1]![n - 1]! * lift / 100;
    const hp = Math.max(1, Math.floor(health(s) * pct / 100)), seed = (chapter * 7919 + n * 131 + slot * 17) * 2654435761 >>> 0;
    return { slot, name, class: cls, cards: [...cards], eyes: null, stats: s, hp, max_hp: hp, shield: 0, asleep: false, statuses: [],
      boss, look: { kind: 'stray', seed, class: cls, boss } };
  });
}

type Live = {
  response: BattleResponse; rng: () => number; deck: HandCard[]; discard: HandCard[]; next: number;
  hp: number[][]; spent: Set<string>; rewound: boolean; teamIds: Member[];
};

export function sampleAdventure(me: { id: number; name: string }, mine: { seed: number; stage: string; name: string; outfit: () => Outfit | null }) {
  const oriens = [orien({ id: me.id, name: mine.name, seed: mine.seed, stage: mine.stage, outfit: mine.outfit(), fed: true })];
  const lenders = [
    orien({ id: 2, name: 'Moss', seed: 2, stage: 'Regular', outfit: { face: 'face-glasses', neck: 'neck-bow' }, fed: true, owner: { id: 2, name: 'mira' }, via: 'crew' }),
    orien({ id: 3, name: 'Lulu', seed: 3, stage: 'Regular', outfit: { hat: 'hat-wizard', neck: 'neck-pendant' }, fed: true, owner: { id: 3, name: 'alex_m' }, via: 'district' }),
    orien({ id: 7, name: 'Nori', seed: 7, stage: 'Regular', outfit: { neck: 'neck-pearls', back: 'back-feathers' }, fed: false, owner: { id: 7, name: 'liam' }, via: 'district' }),
    orien({ id: 110, name: 'Taro', seed: 10, stage: 'Legend', outfit: { face: 'face-shades', neck: 'neck-medal' }, fed: true, owner: { id: 110, name: 'neighbor_10' }, via: 'district' }),
  ] as Lender[];
  // Chapter 1 calmed, chapter 2 up to stage 4, chapter 3 still ahead.
  const chapters = CHAPTERS.map(([name, boss], c) => ({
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

  function deal(live: Live, count: number) {
    const hand = live.response.state.hand;
    let drawn = 0;
    for (let i = 0; i < count && hand.length < 12; i++) {
      if (!live.deck.length) live.deck = live.discard.splice(0).sort(() => live.rng() - .5);
      const next = live.deck.shift();
      if (!next) break;
      hand.push(next);
      drawn++;
    }
    costs(live);
    return drawn;
  }
  // Jam adds 1 to a jammed fighter's cards; Wildcard eyes make its first card of the battle free.
  function costs(live: Live) {
    const view = live.response.state;
    for (const held of view.hand) {
      const owner = view.sides[0].find(f => f.slot === held.slot)!;
      const base = byKey.get(held.card)!.energy;
      const jammed = owner.statuses.some(s => s.status === 'jam') ? 1 : 0;
      held.cost = owner.eyes === 'mismatch' && !live.spent.has('wild' + owner.slot) ? 0 : base + jammed;
    }
  }

  function start(chapter: number, n: number, team: Member[]): BattleResponse {
    const stage = chapters[chapter - 1]?.stages[n - 1];
    if (!stage) throw 'There is no such stage.';
    if (!stage.open) throw n === 1 ? 'Calm the boss of the chapter before to open this one.' : 'Clear the stage before this one first.';
    if (!team.length || team.length > 3) throw 'Pick one to three Oriens for your team.';
    if (!team.some(m => !m.borrowed)) throw 'Bring at least one Orien of your own.';
    const mine = team.map((m, slot): Fighter => {
      const found = m.borrowed ? lenders.find(l => l.id === m.id) : oriens.find(o => o.id === m.id);
      if (!found) throw m.borrowed ? 'You can only borrow Oriens from your crew or your district.' : "That Orien isn't yours.";
      const f = clone(found);
      return { slot, name: f.name, class: f.class, cards: f.cards, eyes: f.eyes, stats: f.stats, hp: f.max_hp, max_hp: f.max_hp,
        shield: 0, asleep: false, statuses: [], boss: null, look: f.look };
    });
    const foes = clone(stage.strays);
    if (param === 'won') for (const foe of foes) foe.hp = Math.min(foe.hp, 40);
    const id = nextId++, r = rng(id * 7919);
    const deck: HandCard[] = [];
    let uid = 0;
    for (const f of mine) for (const key of [...f.cards, ...f.cards]) deck.push({ uid: uid++, card: key, slot: f.slot, cost: 0 });
    deck.sort(() => r() - .5);
    const view: View = {
      round: 1, energy: 3, energy_max: 10, dawn: 10, night: state.sky.night, weather: state.sky.boost,
      sides: [mine, foes], hand: [], deck: 0, discard: 0, enemy_hand: 6, outcome: null,
    };
    const live: Live = {
      response: { id, chapter, stage: n, stage_name: stage.name, state: view, log: [], result: null },
      rng: r, deck, discard: [], next: uid, hp: [], spent: new Set(), rewound: false, teamIds: team,
    };
    deal(live, 6);
    view.deck = live.deck.length;
    battles.set(id, live);
    state.team = team;
    state.battle = live.response;
    return clone(live.response);
  }

  function round(live: Live, picks: number[]): BattleEvent[] {
    const view = live.response.state, r = live.rng, log: BattleEvent[] = [];
    const [mine, foes] = view.sides;
    const chosen = picks.map(uid => view.hand.find(h => h.uid === uid));
    if (chosen.some(c => !c)) throw "That card isn't in your hand.";
    // A fighter's first card costs what the hand says (Jam, Wildcard); the rest cost the card's energy.
    const first = new Set<number>();
    const spend = chosen.reduce((sum, c) => sum + (first.has(c!.slot) ? byKey.get(c!.card)!.energy : (first.add(c!.slot), c!.cost)), 0);
    if (spend > view.energy) throw 'Not enough energy.';
    let energy = view.energy - spend;
    view.hand = view.hand.filter(h => !picks.includes(h.uid));
    live.discard.push(...chosen.map(c => c!));
    for (const c of chosen) live.spent.add('wild' + c!.slot);
    const standing = (side: Fighter[]) => side.filter(f => !f.asleep);
    const front = (side: Fighter[]) => standing(side).sort((a, b) => a.slot - b.slot)[0];
    const status = (f: Fighter, key: StatusKey) => f.statuses.some(s => s.status === key);
    const setStatus = (f: Fighter, side: 0 | 1, key: StatusKey, on: boolean, rounds?: number) => {
      if (on === status(f, key)) { if (on && rounds) f.statuses.find(s => s.status === key)!.rounds = rounds; return; }
      f.statuses = on ? [...f.statuses, rounds ? { status: key, rounds } : { status: key }] : f.statuses.filter(s => s.status !== key);
      log.push({ t: 'status', side, slot: f.slot, status: key, on });
    };
    const over = () => !standing(mine).length || !standing(foes).length;
    function knock(f: Fighter, side: 0 | 1) {
      if (f.hp > 0) return;
      if (side === 0 && f.eyes === 'sleepy' && !live.spent.has('wind' + f.slot)) {
        live.spent.add('wind' + f.slot);
        f.hp = 1;
        log.push({ t: 'stand', side, slot: f.slot, why: 'second_wind' });
        return;
      }
      f.hp = 0; f.asleep = true; f.shield = 0; f.statuses = [];
      log.push({ t: 'sleep', side, slot: f.slot });
    }
    // Every card from both sides, fastest fighter first.
    type Move = { side: 0 | 1; f: Fighter; key: string; uid: number; order: number };
    const moves: Move[] = chosen.map((c, i) => ({ side: 0 as const, f: mine.find(m => m.slot === c!.slot)!, key: c!.card, uid: c!.uid, order: i }));
    for (const foe of standing(foes)) {
      const plays = 1 + (r() < .35 ? 1 : 0);
      for (let i = 0; i < plays; i++) moves.push({ side: 1, f: foe, key: foe.cards[Math.floor(r() * 4)]!, uid: 100 + foe.slot * 10 + i, order: i });
    }
    const speed = (m: Move) => (m.key === 'slipstream' ? 1000 : 0) + m.f.stats.speed + m.f.stats.spirit / 100;
    moves.sort((a, b) => speed(b) - speed(a) || a.order - b.order);
    const played: Record<number, string[]> = { 0: [], 1: [] };
    let split = false;
    for (const move of moves) {
      if (over()) break;
      const { side, f, key } = move, c = byKey.get(key)!;
      if (f.asleep) continue;
      const allies = side ? foes : mine, enemies = side ? mine : foes;
      log.push({ t: 'play', side, slot: f.slot, card: key, uid: move.uid });
      if (status(f, 'jam')) setStatus(f, side, 'jam', false);
      played[side]!.push(key);
      if (c.shield) {
        const targets = key === 'halo' ? standing(allies) : key === 'bubble' ? [standing(allies).sort((a, b) => a.hp / a.max_hp - b.hp / b.max_hp)[0]!] : [f];
        for (const t of targets) {
          const amount = Math.round(c.shield * (t.eyes === 'round' ? 1.05 : 1));
          t.shield += amount;
          log.push({ t: 'shield', side, slot: t.slot, amount, shield: t.shield });
        }
      }
      if (key === 'hop_away') setStatus(f, side, 'hop', true);
      if (key === 'belly_bounce') setStatus(f, side, 'reflect', true);
      if (key === 'beam') setStatus(f, side, 'cheer', true);
      if (key === 'photosynth') {
        const amount = Math.min(view.night ? 50 : 80, f.max_hp - f.hp);
        f.hp += amount;
        log.push({ t: 'heal', side, slot: f.slot, amount, hp: f.hp });
      }
      if (key === 'glow_up' && side === 0) {
        energy = Math.min(10, energy + 1);
        log.push({ t: 'energy', gained: 1, energy });
      }
      if (key === 'stargaze' && side === 0) {
        const count = deal(live, 1);
        if (count) log.push({ t: 'draw', count });
      }
      if (!c.attack) continue;
      const targets = key === 'sunburst' ? standing(enemies)
        : key === 'comet_trail' ? [standing(enemies).sort((a, b) => b.slot - a.slot)[0]!] : [front(enemies)!];
      const strikes = side === 1 && f.boss === 'split' && !split ? 2 : 1;
      if (strikes === 2) { split = true; log.push({ t: 'boss', side, slot: f.slot, what: 'split', hp: f.hp }); }
      for (let s = 0; s < strikes; s++) for (const target of targets) {
        if (!target || target.asleep) continue;
        if (status(f, 'dazzle')) { setStatus(f, side, 'dazzle', false); log.push({ t: 'miss', side: side ? 0 : 1, slot: target.slot, why: 'dazzle' }); continue; }
        if (status(target, 'hop')) { setStatus(target, side ? 0 : 1, 'hop', false); log.push({ t: 'miss', side: side ? 0 : 1, slot: target.slot, why: 'hop' }); continue; }
        const edge = edgeOf(c.class, target.class) as -1 | 0 | 1;
        let damage = c.attack * (1 + edge * .15) * (c.class === f.class ? 1.1 : 1) * (view.weather === c.class ? 1.05 : 1);
        if (key === 'pounce' && target.hp === target.max_hp) damage *= 1.2;
        if (key === 'tiger_rush' && f.hp < f.max_hp / 2) damage *= 1.4;
        if (key === 'leaf_blade' && played[side]!.filter(k => byKey.get(k)!.class === 'grove').length > 1) damage += 40;
        if (status(f, 'gust')) { damage *= .7; setStatus(f, side, 'gust', false); }
        if (status(f, 'cheer') && played[side]!.length > 1) { damage *= 1.2; setStatus(f, side, 'cheer', false); }
        if (side === 0 && target.boss === 'first_checkpoint' && standing(foes).length > 1) damage *= .75;
        const crit = r() < .08 + f.stats.spirit / 1000 + (f.eyes === 'sparkle' ? .1 : 0);
        if (crit) damage *= 1.5;
        damage = Math.round(damage * (.94 + r() * .12));
        const guard = key === 'ram' ? Math.floor(target.shield / 2) : target.shield;
        const blocked = Math.min(guard, damage);
        target.shield -= blocked;
        damage -= blocked;
        target.hp = Math.max(0, target.hp - damage);
        const sideHit = side ? 0 : 1;
        log.push({ t: 'hit', side: sideHit, slot: target.slot, from_side: side, from_slot: f.slot, card: key, damage, blocked,
          hp: target.hp, shield: target.shield, crit, edge });
        if (key === 'kindle') setStatus(target, sideHit, 'burn', true, 2);
        if (key === 'static_ping') setStatus(target, sideHit, 'jam', true);
        if (key === 'gust') setStatus(target, sideHit, 'gust', true);
        if (key === 'dazzle') setStatus(target, sideHit, 'dazzle', true);
        if (key === 'nibble' && damage > 1) {
          const amount = Math.min(Math.floor(damage / 2), f.max_hp - f.hp);
          if (amount > 0) { f.hp += amount; log.push({ t: 'heal', side, slot: f.slot, amount, hp: f.hp }); }
        }
        if (status(target, 'reflect') && damage > 4) {
          const back = Math.round(damage * .2);
          f.hp = Math.max(0, f.hp - back);
          log.push({ t: 'hurt', side, slot: f.slot, damage: back, hp: f.hp, why: 'reflect' });
          knock(f, side);
        }
        if (key === 'ripple') {
          const beside = standing(enemies).find(e => Math.abs(e.slot - target.slot) === 1 && e !== target);
          if (beside) {
            beside.hp = Math.max(0, beside.hp - 20);
            log.push({ t: 'hurt', side: sideHit, slot: beside.slot, damage: 20, hp: beside.hp, why: 'splash' });
            knock(beside, sideHit);
          }
        }
        if (target.boss === 'rewind' && !live.rewound && target.hp > 0 && target.hp < target.max_hp / 2) {
          live.rewound = true;
          target.hp = Math.min(target.max_hp, live.hp.at(-2)?.[target.slot] ?? target.max_hp);
          log.push({ t: 'boss', side: sideHit, slot: target.slot, what: 'rewind', hp: target.hp });
        }
        knock(target, sideHit);
      }
    }
    // The end of the round: burns, then Dawn, then this round's shields and tricks wear off.
    if (!over()) {
      for (const [side, line] of [[0, mine], [1, foes]] as const) for (const f of standing(line)) {
        const burn = f.statuses.find(s => s.status === 'burn');
        if (!burn) continue;
        f.hp = Math.max(0, f.hp - 20);
        log.push({ t: 'hurt', side, slot: f.slot, damage: 20, hp: f.hp, why: 'burn' });
        burn.rounds = (burn.rounds ?? 1) - 1;
        if (burn.rounds <= 0) setStatus(f, side, 'burn', false);
        knock(f, side);
      }
    }
    if (!over() && view.round >= view.dawn) {
      const bite = 30 + 15 * (view.round - view.dawn);
      log.push({ t: 'dawn', damage: bite });
      for (const [side, line] of [[0, mine], [1, foes]] as const) for (const f of standing(line)) {
        f.hp = Math.max(0, f.hp - bite);
        log.push({ t: 'hurt', side, slot: f.slot, damage: bite, hp: f.hp, why: 'dawn' });
        knock(f, side);
      }
    }
    for (const [side, line] of [[0, mine], [1, foes]] as const) for (const f of line) {
      f.shield = 0;
      if (!f.asleep) for (const key of ['hop', 'gust', 'cheer', 'reflect', 'dazzle'] as const) setStatus(f, side, key, false);
    }
    live.hp.push([...foes.map(f => f.hp)]);
    if (over()) {
      const outcome = standing(foes).length ? 'lost' : 'won';
      log.push({ t: 'end', outcome });
      finish(live, outcome);
      return log;
    }
    view.round += 1;
    view.energy = Math.min(view.energy_max, energy + 2);
    log.push({ t: 'round', n: view.round, energy: view.energy });
    const count = deal(live, 3);
    if (count) log.push({ t: 'draw', count });
    view.deck = live.deck.length;
    view.discard = live.discard.length;
    return log;
  }

  function finish(live: Live, outcome: 'won' | 'lost') {
    const response = live.response, view = response.state;
    view.outcome = outcome;
    view.hand = [];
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
        round(live, live.response.state.hand.filter(h => h.cost <= 3).slice(0, 2).map(h => h.uid));
        round(live, []);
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
      if (number !== live.response.state.round) return Promise.reject('That round was already played. Open the battle again to carry on.');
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
