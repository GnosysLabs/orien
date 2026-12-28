// How an Orien (the pet) looks, drawn by code from its seed. The Market
// keeps only the seed and the name; every app draws the same creature from
// it. Never reorder or change the draws below: that would change how every
// Orien already hatched looks. What it wears (outfits.ts) is drawn over it.

import { dress, PIECES, type Outfit } from './outfits.ts';
import { cutOut, express, REACH } from './expressions.ts';
import type { StickerMood } from './stickers.ts';

/** Its level by days fed: Visitor, Local at 7, Regular at 30, Legend at 100. */
export type Stage = 'Visitor' | 'Local' | 'Regular' | 'Legend';
/** Its battle evolution form: 0 Base (Lv. 1–9), 1 Evolved (Lv. 10–19), 2 Final (Lv. 20+). */
export type Evo = 0 | 1 | 2;
/** Normalizes any evolution value from the Market. */
export const evoOf = (value: number | null | undefined): Evo => value === 2 ? 2 : value === 1 ? 1 : 0;
// A Market from before the levels were renamed still sends these.
const RENAMED: Record<string, Stage> = { Baby: 'Visitor', Young: 'Local', Grown: 'Regular', Radiant: 'Legend' };
/** The level as this app names it, whichever name the Market sent. */
export const level = (stage: string): Stage => RENAMED[stage] ?? stage as Stage;
/** The Market's moods: fed today, or 1, 2, 3 and 4+ days without food. */
export type Mood = 'fed' | 'hungry' | 'missed' | 'sleepy' | 'asleep';

type Palette = { b: string; a: string; g: string; rare?: 'prism' | 'cosmic' };
export type Looks = {
  seed: number; pal: Palette; shape: string; eyes: string; mouth: string; ears: string; mark: string; tail: string;
};

function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = a + 0x6D2B79F5 | 0;
    let t = Math.imul(a ^ a >>> 15, 1 | a);
    t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
    return ((t ^ t >>> 14) >>> 0) / 4294967296;
  };
}
const pick = <T,>(r: () => number, list: readonly T[]) => list[Math.floor(r() * list.length)]!;
const f1 = (n: number) => n.toFixed(1);
function mix(from: string, to: string, k: number) {
  const parts = (x: string) => [1, 3, 5].map(i => parseInt(x.slice(i, i + 2), 16));
  const a = parts(from), b = parts(to);
  return '#' + a.map((v, i) => Math.round(v + (b[i]! - v) * k).toString(16).padStart(2, '0')).join('');
}

const PALETTES: Palette[] = [
  { b: '#ffb86b', a: '#ff6f7d', g: '#ffcf7a' }, { b: '#3fd3c4', a: '#3a8bff', g: '#76f3ff' },
  { b: '#9d86ff', a: '#ff79d2', g: '#c3a6ff' }, { b: '#86cf63', a: '#2f9e6e', g: '#bff58a' },
  { b: '#ff7a59', a: '#ffc93d', g: '#ff9d6b' }, { b: '#9fd2ff', a: '#6b8cff', g: '#d2eeff' },
  { b: '#ff8db6', a: '#a86bff', g: '#ffb3cf' }, { b: '#ffcf54', a: '#ff8f1f', g: '#ffe184' },
  { b: '#6a74f5', a: '#33d6ff', g: '#9aa3ff' }, { b: '#ff9a7c', a: '#35d1b1', g: '#ffc1ad' },
  { b: '#d3a6ff', a: '#5fe3ff', g: '#e6c6ff' }, { b: '#7ee8c3', a: '#ff8fa3', g: '#aef7dc' },
];
const PRISM: Palette = { b: '#ffb3e1', a: '#7a5cff', g: '#ffffff', rare: 'prism' };
const COSMIC: Palette = { b: '#2b2266', a: '#9f8cff', g: '#8d7bff', rare: 'cosmic' };
const SHAPES = ['orb', 'bean', 'drop', 'bun', 'star', 'cloud'];
const EYES = ['round', 'round', 'sparkle', 'sparkle', 'sleepy', 'dot', 'happy', 'star', 'cyclops', 'mismatch'];
const MOUTHS = ['smile', 'smile', 'cat', 'o', 'fang'];
const EARS = ['none', 'cat', 'bunny', 'antenna', 'horns', 'sprout', 'flame', 'rays'];
const MARKS = ['none', 'spots', 'belly', 'belly', 'stripes', 'freckles'];
const TAILS = ['none', 'none', 'wisp', 'comet', 'fluffy', 'leaf', 'ring'];

const cache = new Map<number, Looks>();
/** The Orien that `seed` draws: 12 coats plus two rare ones (4% each). */
export function looks(seed: number): Looks {
  const known = cache.get(seed);
  if (known) return known;
  const r = rng(seed), x = r();
  const pal = x < .04 ? PRISM : x < .08 ? COSMIC : pick(r, PALETTES);
  const made = { seed, pal, shape: pick(r, SHAPES), eyes: pick(r, EYES), mouth: pick(r, MOUTHS), ears: pick(r, EARS),
    mark: pick(r, MARKS), tail: pick(r, TAILS) };
  if (cache.size > 64) cache.clear();
  cache.set(seed, made);
  return made;
}

type Geometry = { cx: number; cy: number; rx: number; ry: number; ty: number; fy: number; b: string; a: string; gl: string;
  id: string; seed: number; little: boolean };
const DIM: Record<string, [number, number, number]> = {
  orb: [58, 54, 1], bean: [55, 58, 1], drop: [54, 56, 1.18], bun: [66, 46, 1], star: [58, 56, 1.13], cloud: [60, 52, 1.05],
};
function point(shape: string, cx: number, cy: number, rx: number, ry: number, angle: number) {
  let r = 1;
  if (shape === 'star') r = 1 + .13 * Math.cos(5 * (angle + Math.PI / 2));
  if (shape === 'cloud') r = 1 + .05 * Math.cos(8 * (angle + Math.PI / 2));
  const c = Math.cos(angle), s = Math.sin(angle);
  let x = c * rx * r, y = s * ry * r;
  if (shape === 'drop') { const t = (s + 1) / 2; x *= .55 + .45 * Math.pow(t, .6); if (y < 0) y *= 1.18; }
  if (shape === 'bean') x *= 1 + .08 * s;
  if (shape === 'bun') { x = Math.sign(c) * Math.pow(Math.abs(c), .6) * rx; y = Math.sign(s) * Math.pow(Math.abs(s), .75) * ry; }
  return [cx + x, cy + y] as const;
}
function bodyPath(shape: string, cx: number, cy: number, rx: number, ry: number) {
  const n = 48, p: (readonly [number, number])[] = [];
  for (let i = 0; i < n; i++) p.push(point(shape, cx, cy, rx, ry, i / n * Math.PI * 2 - Math.PI / 2));
  let d = `M${f1(p[0]![0])},${f1(p[0]![1])}`;
  for (let i = 0; i < n; i++) {
    const p0 = p[(i - 1 + n) % n]!, q1 = p[i]!, q2 = p[(i + 1) % n]!, p3 = p[(i + 2) % n]!;
    d += `C${f1(q1[0] + (q2[0] - p0[0]) / 6)},${f1(q1[1] + (q2[1] - p0[1]) / 6)} ${f1(q2[0] - (p3[0] - q1[0]) / 6)},${f1(q2[1] - (p3[1] - q1[1]) / 6)} ${f1(q2[0])},${f1(q2[1])}`;
  }
  return d + 'Z';
}
const star4 = (x: number, y: number, s: number) =>
  `M${x},${y - s}Q${x + s * .18},${y - s * .18} ${x + s},${y}Q${x + s * .18},${y + s * .18} ${x},${y + s}Q${x - s * .18},${y + s * .18} ${x - s},${y}Q${x - s * .18},${y - s * .18} ${x},${y - s}Z`;
function star5(x: number, y: number, outer: number, inner: number) {
  let d = '';
  for (let i = 0; i < 10; i++) {
    const a = -Math.PI / 2 + i * Math.PI / 5, q = i % 2 ? inner : outer;
    d += (i ? 'L' : 'M') + f1(x + Math.cos(a) * q) + ',' + f1(y + Math.sin(a) * q);
  }
  return d + 'Z';
}
const INK = '#1c1628';

function eyeSet(T: Looks, G: Geometry, face: 'happy' | 'hungry' | 'asleep') {
  const { cx, fy } = G, dx = 21, ey = fy - 4, out: string[] = [];
  if (face === 'asleep') {
    for (const s of [-1, 1]) out.push(`<path d="M${cx + s * dx - 9},${ey} Q${cx + s * dx},${ey + 7} ${cx + s * dx + 9},${ey}" stroke="${INK}" stroke-width="3.4" fill="none" stroke-linecap="round"/>`);
    return out.join('');
  }
  const one = (x: number, y: number, k: number, type: string) => {
    if (type === 'dot') return `<ellipse cx="${x}" cy="${y}" rx="${5.5 * k}" ry="${7 * k}" fill="${INK}"/><circle cx="${x - 1.6 * k}" cy="${y - 2.6 * k}" r="${1.8 * k}" fill="#fff"/>`;
    if (type === 'happy') return `<path d="M${x - 9 * k},${y + 3} Q${x},${y - 9 * k} ${x + 9 * k},${y + 3}" stroke="${INK}" stroke-width="3.6" fill="none" stroke-linecap="round"/>`;
    const big = type === 'sparkle' || type === 'cyclops';
    let s = `<ellipse cx="${x}" cy="${y}" rx="${(big ? 13 : 11) * k}" ry="${(big ? 14 : 12) * k}" fill="#fff"/>`;
    if (type === 'star') s += `<path d="${star5(x, y + 1, 8.5 * k, 3.8 * k)}" fill="${T.pal.a}"/><circle cx="${x}" cy="${y + 1}" r="${2.4 * k}" fill="${INK}"/>`;
    else if (big) s += `<circle cx="${x}" cy="${y + 1.5}" r="${9.5 * k}" fill="${mix(T.pal.a, '#000000', .15)}"/><circle cx="${x}" cy="${y + 1.5}" r="${5.6 * k}" fill="${INK}"/><circle cx="${x + 3.5 * k}" cy="${y + 5 * k}" r="${1.6 * k}" fill="#fff" opacity=".8"/>`;
    else s += `<circle cx="${x}" cy="${y + 1.5}" r="${7 * k}" fill="${INK}"/>`;
    if (type !== 'star') s += `<circle cx="${x - 3.2 * k}" cy="${y - 3.6 * k}" r="${2.8 * k}" fill="#fff"/>`;
    if (type === 'sleepy') s += `<path d="M${x - 12 * k},${y - 1} Q${x},${y - 15 * k} ${x + 12 * k},${y - 1} L${x + 12 * k},${y - 16 * k} L${x - 12 * k},${y - 16 * k}Z" fill="${T.pal.b}"/><path d="M${x - 11.5 * k},${y - 1} Q${x},${y - 4 * k} ${x + 11.5 * k},${y - 1}" stroke="${INK}" stroke-width="2" fill="none"/>`;
    return s;
  };
  const k = G.little ? 1.15 : 1;
  if (T.eyes === 'cyclops') out.push(one(cx, ey - 2, 1.35 * k, 'cyclops'));
  else if (T.eyes === 'mismatch') { out.push(one(cx - dx, ey, 1.12 * k, 'round')); out.push(one(cx + dx, ey + 1, .7 * k, 'round')); }
  else for (const s of [-1, 1]) out.push(one(cx + s * dx, ey, k, T.eyes));
  const brows = face === 'hungry'
    ? `<path d="M${cx - 30},${ey - 17} L${cx - 13},${ey - 21}M${cx + 30},${ey - 17} L${cx + 13},${ey - 21}" stroke="${INK}" stroke-width="3" stroke-linecap="round"/>` : '';
  return `<g class="eyes">${out.join('')}</g>${brows}`;
}

function mouthOf(T: Looks, G: Geometry, face: 'happy' | 'hungry' | 'asleep', eat: boolean) {
  const x = G.cx, y = G.fy + 15;
  if (eat) return `<g class="mouth"><ellipse cx="${x}" cy="${y + 1}" rx="8" ry="7" fill="${INK}"/><ellipse cx="${x}" cy="${y + 4}" rx="4.5" ry="2.6" fill="#ff7d92"/></g>`;
  if (face === 'asleep') return `<g class="mouth"><ellipse cx="${x}" cy="${y + 1}" rx="3" ry="3.6" fill="${INK}"/></g>`;
  if (face === 'hungry') return `<g class="mouth"><path d="M${x - 7},${y + 3} Q${x},${y - 3} ${x + 7},${y + 3}" stroke="${INK}" stroke-width="3" fill="none" stroke-linecap="round"/></g>`;
  const mouths: Record<string, string> = {
    smile: `<path d="M${x - 8},${y - 1} Q${x},${y + 7} ${x + 8},${y - 1}" stroke="${INK}" stroke-width="3" fill="none" stroke-linecap="round"/>`,
    cat: `<path d="M${x - 9},${y - 1} Q${x - 4.5},${y + 5} ${x},${y - 1} Q${x + 4.5},${y + 5} ${x + 9},${y - 1}" stroke="${INK}" stroke-width="2.8" fill="none" stroke-linecap="round"/>`,
    o: `<ellipse cx="${x}" cy="${y + 1}" rx="3.6" ry="4.6" fill="${INK}"/>`,
    fang: `<path d="M${x - 9},${y - 1} Q${x},${y + 8} ${x + 9},${y - 1}" stroke="${INK}" stroke-width="3" fill="none" stroke-linecap="round"/><path d="M${x + 2},${y + 2.4} L${x + 4.5},${y + 7} L${x + 6.5},${y + 1.4}Z" fill="#fff"/>`,
  };
  return `<g class="mouth">${mouths[T.mouth] ?? ''}</g>`;
}

function earsOf(T: Looks, G: Geometry) {
  const { cx, ty, b, a, gl } = G, dk = mix(b, '#000000', .18), lt = mix(b, '#ffffff', .35);
  const side = (draw: (s: number) => string) => [-1, 1].map(draw).join('');
  switch (T.ears) {
    case 'cat': return side(s => `<path d="M${cx + s * 14},${ty + 16} L${cx + s * 40},${ty - 18} L${cx + s * 46},${ty + 26}Z" fill="${dk}"/><path d="M${cx + s * 22},${ty + 14} L${cx + s * 38},${ty - 6} L${cx + s * 41},${ty + 18}Z" fill="${a}" opacity=".7"/>`);
    case 'bunny': return side(s => `<ellipse cx="${cx + s * 20}" cy="${ty - 16}" rx="11" ry="30" transform="rotate(${s * 14} ${cx + s * 20} ${ty - 16})" fill="${dk}"/><ellipse cx="${cx + s * 20}" cy="${ty - 14}" rx="5" ry="20" transform="rotate(${s * 14} ${cx + s * 20} ${ty - 14})" fill="${a}" opacity=".6"/>`);
    case 'antenna': return side(s => `<path d="M${cx + s * 12},${ty + 10} Q${cx + s * 18},${ty - 18} ${cx + s * 30},${ty - 28}" stroke="${dk}" stroke-width="3.5" fill="none" stroke-linecap="round"/><circle class="tw" cx="${cx + s * 31}" cy="${ty - 29}" r="7" fill="${gl}"/>`);
    case 'horns': return side(s => `<path d="M${cx + s * 14},${ty + 12} Q${cx + s * 24},${ty - 16} ${cx + s * 38},${ty - 22} Q${cx + s * 30},${ty - 4} ${cx + s * 30},${ty + 16}Z" fill="${lt}" stroke="${dk}" stroke-width="1.5"/>`);
    case 'sprout': return `<path d="M${cx},${ty + 8} Q${cx + 2},${ty - 8} ${cx},${ty - 16}" stroke="#4caf6a" stroke-width="3.5" fill="none" stroke-linecap="round"/><path d="M${cx},${ty - 14} Q${cx - 22},${ty - 30} ${cx - 28},${ty - 14} Q${cx - 14},${ty - 6} ${cx},${ty - 14}Z" fill="#7ad36b"/><path d="M${cx},${ty - 16} Q${cx + 20},${ty - 36} ${cx + 28},${ty - 20} Q${cx + 14},${ty - 10} ${cx},${ty - 16}Z" fill="#9be37f"/>`;
    case 'flame': return `<path class="flick" d="M${cx},${ty - 30} Q${cx + 16},${ty - 12} ${cx + 10},${ty + 6} Q${cx},${ty + 12} ${cx - 10},${ty + 6} Q${cx - 16},${ty - 10} ${cx - 3},${ty - 18} Q${cx - 2},${ty - 8} ${cx + 3},${ty - 12} Q${cx + 6},${ty - 20} ${cx},${ty - 30}Z" fill="${gl}"/><path class="flick" d="M${cx},${ty - 14} Q${cx + 7},${ty - 4} ${cx + 4},${ty + 6} L${cx - 4},${ty + 6} Q${cx - 7},${ty - 4} ${cx},${ty - 14}Z" fill="#fff" opacity=".7"/>`;
    case 'rays': {
      let s = '';
      for (let i = -2; i <= 2; i++) s += `<rect x="${cx - 3.5}" y="${ty - 26}" width="7" height="20" rx="3.5" fill="${gl}" transform="rotate(${i * 22} ${cx} ${ty + 16})"/>`;
      return s;
    }
  }
  return '';
}

function tailOf(T: Looks, G: Geometry, part: 'back' | 'front') {
  const { cx, cy, rx, ry, b, a, gl, id } = G, dk = mix(b, '#000000', .15), sx = cx + rx * .82, sy = cy + ry * .45;
  if (T.tail === 'ring') {
    const arc = (sweep: number) => `<path d="M${cx - 88},${cy + 6} A88 19 0 0 ${sweep} ${cx + 88},${cy + 6}" stroke="${a}" stroke-width="6" fill="none" opacity=".9" transform="rotate(-12 ${cx} ${cy + 6})"/>`;
    return part === 'back' ? arc(1) : arc(0);
  }
  if (part !== 'back') return '';
  switch (T.tail) {
    case 'wisp': return `<path d="M${sx - 6},${sy} C${sx + 26},${sy + 12} ${sx + 40},${sy - 26} ${sx + 22},${sy - 36}" stroke="${dk}" stroke-width="10" fill="none" stroke-linecap="round"/><circle cx="${sx + 20}" cy="${sy - 37}" r="6" fill="${gl}"/>`;
    case 'comet': return `<path d="M${sx - 10},${sy - 12} L${sx + 66},${sy - 36} L${sx - 4},${sy + 10}Z" fill="url(#${id}c)"/>`;
    case 'fluffy': return `<circle cx="${sx + 12}" cy="${sy + 2}" r="13" fill="${mix(b, '#ffffff', .3)}"/><circle cx="${sx + 22}" cy="${sy - 9}" r="10" fill="${mix(b, '#ffffff', .45)}"/><circle cx="${sx + 8}" cy="${sy - 12}" r="8" fill="${mix(b, '#ffffff', .2)}"/>`;
    case 'leaf': return `<path d="M${sx - 4},${sy} Q${sx + 30},${sy - 6} ${sx + 44},${sy - 30} Q${sx + 14},${sy - 30} ${sx - 4},${sy}Z" fill="${a}"/><path d="M${sx},${sy - 2} Q${sx + 22},${sy - 12} ${sx + 40},${sy - 28}" stroke="#fff" stroke-width="1.5" opacity=".5" fill="none"/>`;
  }
  return '';
}

function markOf(T: Looks, G: Geometry) {
  const { cx, cy, rx, ry, a, b, seed } = G, r = rng(seed + 7);
  switch (T.mark) {
    case 'spots': {
      let s = '';
      for (let i = 0; i < 6; i++) s += `<circle cx="${f1(cx + (r() - .5) * rx * 1.7)}" cy="${f1(cy + (r() - .5) * ry * 1.5)}" r="${f1(5 + r() * 8)}" fill="${a}" opacity=".32"/>`;
      return s;
    }
    case 'belly': return `<ellipse cx="${cx}" cy="${cy + ry * .42}" rx="${rx * .6}" ry="${ry * .48}" fill="${mix(b, '#ffffff', .55)}" opacity=".85"/>`;
    case 'stripes': return [0, 1, 2].map(i => `<path d="M${cx - rx - 5},${cy - ry * .55 + i * 15} Q${cx},${cy - ry * .75 + i * 15} ${cx + rx + 5},${cy - ry * .55 + i * 15}" stroke="${a}" stroke-width="6" fill="none" opacity=".3"/>`).join('');
    case 'freckles': return [[-34, 10], [-27, 16], [-38, 18], [34, 10], [27, 16], [38, 18]].map(([x, y]) => `<path d="${star4(cx + x!, G.fy + y!, 3.2)}" fill="#fff" opacity=".62"/>`).join('');
  }
  return '';
}

const SCALE: Record<Stage, number> = { Visitor: .64, Local: .82, Regular: 1, Legend: 1 };
const EVO_LIFT: Record<Evo, Record<Stage, number>> = {
  0: { Visitor: .64, Local: .82, Regular: 1, Legend: 1 },
  1: { Visitor: .72, Local: .88, Regular: 1.03, Legend: 1.03 },
  2: { Visitor: .78, Local: .94, Regular: 1.06, Legend: 1.06 },
};
let ids = 0;

/** The six battle classes from body shape, matching battle/cards.rs. */
function classOfShape(shape: string): 'solar' | 'astral' | 'grove' | 'tidal' | 'ember' | 'storm' {
  switch (shape) {
    case 'orb': return 'solar';
    case 'star': return 'astral';
    case 'bean': return 'grove';
    case 'drop': return 'tidal';
    case 'bun': return 'ember';
    default: return 'storm';
  }
}

/** Back flourish added at Final evolution (evo 2), tucked behind the body. */
function evoBack(T: Looks, G: Geometry, evo: Evo, hasBackOutfit: boolean) {
  if (evo < 2 || hasBackOutfit) return '';
  const { cx, cy, rx, a, gl, b } = G, dk = mix(b, '#000000', .22);
  const side = (draw: (s: number) => string) => [-1, 1].map(draw).join('');
  switch (classOfShape(T.shape)) {
    case 'solar':
      return side(s => `<g class="flap ${s < 0 ? 'l' : 'r'}">`
        + `<path d="M${cx + s * (rx - 10)},${cy - 2} L${cx + s * (rx + 28)},${cy - 34} L${cx + s * (rx + 18)},${cy + 4} Z" fill="${gl}" opacity=".88"/>`
        + `<path d="M${cx + s * (rx - 8)},${cy + 6} L${cx + s * (rx + 32)},${cy - 10} L${cx + s * (rx + 12)},${cy + 22} Z" fill="${a}" opacity=".82"/>`
        + `<path d="M${cx + s * (rx - 6)},${cy + 14} L${cx + s * (rx + 22)},${cy + 18} L${cx + s * (rx + 4)},${cy + 30} Z" fill="${gl}" opacity=".7"/>`
        + `</g>`);
    case 'astral':
      return side(s => `<g class="flap ${s < 0 ? 'l' : 'r'}">`
        + `<path d="M${cx + s * (rx - 6)},${cy - 14} Q${cx + s * (rx + 34)},${cy - 34} ${cx + s * (rx + 28)},${cy + 6} Q${cx + s * (rx + 16)},${cy - 10} ${cx + s * (rx - 4)},${cy + 2} Z" fill="${gl}" opacity=".88"/>`
        + `<path class="tw" d="${star4(cx + s * (rx + 26), cy - 22, 5.5)}" fill="#fff"/>`
        + `<path d="M${cx + s * (rx - 4)},${cy + 8} Q${cx + s * (rx + 24)},${cy + 10} ${cx + s * (rx + 16)},${cy + 28} Q${cx + s * (rx + 8)},${cy + 18} ${cx + s * (rx - 2)},${cy + 22} Z" fill="${a}" opacity=".78"/>`
        + `</g>`);
    case 'grove':
      return side(s => `<g class="flap ${s < 0 ? 'l' : 'r'}">`
        + `<path d="M${cx + s * (rx - 8)},${cy + 4} Q${cx + s * (rx + 24)},${cy - 40} ${cx + s * (rx + 32)},${cy - 10} Q${cx + s * (rx + 20)},${cy + 22} ${cx + s * (rx - 6)},${cy + 18} Z" fill="#59b86b" stroke="${mix('#59b86b', '#000000', .28)}" stroke-width="1.4"/>`
        + `<path d="M${cx + s * (rx - 4)},${cy + 8} Q${cx + s * (rx + 14)},${cy - 12} ${cx + s * (rx + 28)},${cy - 8}" stroke="#d9ffb8" stroke-width="1.6" fill="none" opacity=".75"/>`
        + `</g>`);
    case 'tidal':
      return side(s => `<g class="flap ${s < 0 ? 'l' : 'r'}">`
        + `<path d="M${cx + s * (rx - 8)},${cy - 6} Q${cx + s * (rx + 26)},${cy - 28} ${cx + s * (rx + 30)},${cy + 4} Q${cx + s * (rx + 26)},${cy + 26} ${cx + s * (rx - 6)},${cy + 20} Z" fill="${gl}" opacity=".78" stroke="${a}" stroke-width="1.4"/>`
        + `<path d="M${cx + s * (rx - 2)},${cy} L${cx + s * (rx + 22)},${cy - 8} M${cx + s * (rx - 2)},${cy + 10} L${cx + s * (rx + 20)},${cy + 12}" stroke="#fff" stroke-width="1.4" opacity=".6" stroke-linecap="round"/>`
        + `</g>`);
    case 'ember':
      return side(s => `<g class="flap ${s < 0 ? 'l' : 'r'}">`
        + `<path class="flick" d="M${cx + s * (rx - 8)},${cy + 16} Q${cx + s * (rx + 10)},${cy - 30} ${cx + s * (rx + 26)},${cy - 34} Q${cx + s * (rx + 32)},${cy - 4} ${cx + s * (rx + 20)},${cy + 16} Q${cx + s * (rx + 10)},${cy + 28} ${cx + s * (rx - 6)},${cy + 24} Z" fill="${a}"/>`
        + `<path class="flick" d="M${cx + s * (rx - 2)},${cy + 10} Q${cx + s * (rx + 10)},${cy - 14} ${cx + s * (rx + 20)},${cy - 16} Q${cx + s * (rx + 18)},${cy + 6} ${cx + s * (rx + 4)},${cy + 14} Z" fill="${gl}" opacity=".9"/>`
        + `</g>`);
    case 'storm':
      return side(s => `<g class="flap ${s < 0 ? 'l' : 'r'}">`
        + `<path d="M${cx + s * (rx - 10)},${cy - 4} L${cx + s * (rx + 24)},${cy - 30} L${cx + s * (rx + 12)},${cy - 4} L${cx + s * (rx + 32)},${cy - 6} L${cx + s * (rx + 6)},${cy + 22} Z" fill="${gl}" stroke="${dk}" stroke-width="1.3" stroke-linejoin="round"/>`
        + `<path d="M${cx + s * (rx + 2)},${cy - 4} L${cx + s * (rx + 18)},${cy - 16}" stroke="#fff" stroke-width="1.5" opacity=".75" stroke-linecap="round"/>`
        + `</g>`);
  }
}

/** Evolution upgrades layered on ears (and a small crest if ears are 'none'). */
function evoEars(T: Looks, G: Geometry, evo: Evo) {
  if (evo === 0) return '';
  const { cx, ty, b, a, gl } = G, dk = mix(b, '#000000', .2), lt = mix(b, '#ffffff', .55);
  const side = (draw: (s: number) => string) => [-1, 1].map(draw).join('');
  let s = '';
  switch (T.ears) {
    case 'cat':
      // Lynx tufts at evo 1, tall gilded tips at evo 2.
      s = side(x => `<path d="M${cx + x * 40},${ty - 16} L${cx + x * (48 + evo * 4)},${ty - (26 + evo * 5)} L${cx + x * 42},${ty - 6} Z" fill="${evo === 2 ? gl : a}"/>`);
      break;
    case 'bunny':
      // Swept ear bands at evo 1, luminous tips at evo 2.
      s = side(x => `<ellipse cx="${cx + x * (24 + evo * 2)}" cy="${ty - 36}" rx="6.5" ry="${evo === 2 ? 9 : 6}" transform="rotate(${x * 18} ${cx + x * (24 + evo * 2)} ${ty - 36})" fill="${evo === 2 ? gl : a}" opacity=".9"/>`);
      break;
    case 'antenna':
      s = side(x => `<path class="tw" d="${star4(cx + x * 31, ty - 29, evo === 2 ? 12 : 8.5)}" fill="${evo === 2 ? '#fff' : gl}"/>`
        + (evo === 2 ? `<path d="M${cx + x * 18},${ty - 10} Q${cx + x * 28},${ty - 20} ${cx + x * 42},${ty - 22}" stroke="${dk}" stroke-width="2.6" fill="none" stroke-linecap="round"/><circle cx="${cx + x * 43}" cy="${ty - 22}" r="4.5" fill="${a}"/>` : ''));
      break;
    case 'horns':
      s = side(x => `<path d="M${cx + x * 30},${ty - 14} Q${cx + x * (46 + evo * 4)},${ty - (28 + evo * 5)} ${cx + x * (42 + evo * 6)},${ty - (38 + evo * 6)} Q${cx + x * 38},${ty - 18} ${cx + x * 32},${ty - 4} Z" fill="${evo === 2 ? gl : lt}" stroke="${dk}" stroke-width="1.3"/>`
        + `<path d="M${cx + x * 25},${ty - 8} L${cx + x * 33},${ty - 4}" stroke="${a}" stroke-width="3" stroke-linecap="round"/>`);
      break;
    case 'sprout':
      // A blossom opens on top of the sprout!
      s = `<circle cx="${cx}" cy="${ty - 20}" r="${evo === 2 ? 8 : 5.5}" fill="${evo === 2 ? '#ffd95e' : '#ffb3d1'}" stroke="${dk}" stroke-width="1.2"/>`
        + (evo === 2 ? [0, 72, 144, 216, 288].map(deg => `<circle cx="${f1(cx + Math.cos(deg * Math.PI / 180) * 8)}" cy="${f1(ty - 20 + Math.sin(deg * Math.PI / 180) * 8)}" r="4.5" fill="#fff0f6"/>`).join('') + `<circle cx="${cx}" cy="${ty - 20}" r="4.5" fill="#ffd95e"/>` : '');
      break;
    case 'flame':
      s = side(x => `<path class="flick" d="M${cx + x * 12},${ty + 2} Q${cx + x * 26},${ty - 18} ${cx + x * (20 + evo * 3)},${ty - (22 + evo * 7)} Q${cx + x * 12},${ty - 12} ${cx + x * 8},${ty + 2} Z" fill="${evo === 2 ? '#fff6c2' : a}" opacity=".9"/>`);
      break;
    case 'rays':
      for (let i = -3; i <= 3; i++) if (evo === 2 || Math.abs(i) === 3) {
        s += `<rect x="${cx - 2.5}" y="${ty - (31 + evo * 5)}" width="5" height="${12 + evo * 4}" rx="2.5" fill="${evo === 2 ? '#fff' : a}" opacity=".9" transform="rotate(${i * 19} ${cx} ${ty + 16})"/>`;
      }
      break;
    default:
      // Ears 'none': a crisp evolution crest grows on the brow.
      s = `<path d="M${cx - (8 + evo * 2)},${ty + 8} L${cx},${ty - (10 + evo * 7)} L${cx + (8 + evo * 2)},${ty + 8} Z" fill="${evo === 2 ? gl : a}" stroke="${dk}" stroke-width="1.3" stroke-linejoin="round"/>`;
      break;
  }
  return s;
}

/** Evolution upgrades layered on the tail (full and portrait views). */
function evoTail(T: Looks, G: Geometry, evo: Evo, part: 'back' | 'front') {
  if (evo === 0) return '';
  const { cx, cy, rx, ry, a, gl } = G, sx = cx + rx * .82, sy = cy + ry * .45;
  if (T.tail === 'ring') {
    if (evo < 2) return '';
    const arc = (sweep: number) => `<path d="M${cx - 94},${cy + 8} A94 22 0 0 ${sweep} ${cx + 94},${cy + 8}" stroke="${gl}" stroke-width="3" fill="none" opacity=".8" stroke-dasharray="10 6" transform="rotate(-12 ${cx} ${cy + 8})"/>`;
    return part === 'back' ? arc(1) : arc(0);
  }
  if (part !== 'back') return '';
  switch (T.tail) {
    case 'wisp': return `<path class="tw" d="${star4(sx + 20, sy - 37, evo === 2 ? 12 : 8.5)}" fill="#fff"/>`;
    case 'comet': return `<path d="M${sx + 44},${sy - 28} L${sx + (72 + evo * 8)},${sy - (44 + evo * 5)} L${sx + 40},${sy - 14} Z" fill="${a}" opacity=".65"/><path class="tw" d="${star4(sx + 66, sy - 36, evo === 2 ? 8 : 5.5)}" fill="#fff"/>`;
    case 'fluffy': return `<circle cx="${sx + 26}" cy="${sy - 16}" r="${evo === 2 ? 10 : 7}" fill="${gl}" opacity=".85"/>` + (evo === 2 ? `<path class="tw" d="${star4(sx + 30, sy - 24, 6)}" fill="#fff"/>` : '');
    case 'leaf': return `<path d="M${sx - 2},${sy + 4} Q${sx + 34},${sy + 8} ${sx + (48 + evo * 6)},${sy - (16 + evo * 4)} Q${sx + 22},${sy - 10} ${sx - 2},${sy + 4} Z" fill="${gl}" opacity=".85"/>`;
    case 'none': return `<path d="M${sx - 8},${sy + 2} Q${sx + 18},${sy + 4} ${sx + (22 + evo * 6)},${sy - (14 + evo * 6)} Q${sx + 12},${sy - 6} ${sx - 6},${sy - 4} Z" fill="${a}" opacity=".85"/>`;
  }
  return '';
}

/** How far from the middle an evolved Orien's tail reaches: a comet's or a
 *  leaf's goes past its portrait, so a cut-off picture has to make room. */
export function evoReach(seed: number, evo: Evo) {
  const T = looks(seed), from = DIM[T.shape]![0] * .82;
  return evo === 0 ? 0 : T.tail === 'comet' ? from + 74 + evo * 8 : T.tail === 'leaf' ? from + 50 + evo * 6 : 0;
}

/** Clipped body accent marks that appear at Evolved (1) and Final (2) forms. */
function evoMark(T: Looks, G: Geometry, evo: Evo) {
  if (evo === 0) return '';
  const { cx, cy, rx, ry, a, gl } = G;
  // A crisp chest chevron/crest and, at evo 2, bright rim arcs along the shoulders.
  const y = cy + ry * .52;
  let s = `<path d="M${cx - 18},${y} L${cx},${y + 11} L${cx + 18},${y} L${cx},${y + 4} Z" fill="${evo === 2 ? gl : a}" opacity="${evo === 2 ? .9 : .65}"/>`;
  if (evo === 2) {
    s += `<path d="M${cx - rx * .85},${cy + ry * .25} Q${cx},${cy + ry * .92} ${cx + rx * .85},${cy + ry * .25}" stroke="${gl}" stroke-width="4" fill="none" opacity=".55" stroke-linecap="round"/>`;
    s += `<path d="M${cx - 11},${y + 11} L${cx},${y + 18} L${cx + 11},${y + 11}" stroke="#fff" stroke-width="2" fill="none" opacity=".6" stroke-linecap="round" stroke-linejoin="round"/>`;
  }
  if (T.mark === 'none') {
    s += `<circle cx="${cx}" cy="${y - 4}" r="${evo === 2 ? 4.5 : 3}" fill="#fff" opacity=".75"/>`;
  }
  return s;
}

/** Forehead gem / crown star visible even in small avatars when evolved. */
function evoCrown(T: Looks, G: Geometry, evo: Evo, hasHat: boolean) {
  if (evo === 0 || hasHat) return '';
  const { cx, ty, a, gl } = G;
  if (evo === 1) {
    // Small confident forehead mark.
    return `<path d="M${cx},${ty + 11} L${cx + 5},${ty + 17} L${cx},${ty + 23} L${cx - 5},${ty + 17} Z" fill="${gl}" stroke="${mix(a, '#000000', .2)}" stroke-width="1"/>`;
  }
  // Final form: luminous forehead crest + floating halo star above the crown.
  const crown = `<path d="M${cx},${ty + 8} L${cx + 6.5},${ty + 16} L${cx},${ty + 24} L${cx - 6.5},${ty + 16} Z" fill="${gl}" stroke="#fff" stroke-width="1.2"/>`
    + `<circle cx="${cx}" cy="${ty + 16}" r="2.2" fill="#fff"/>`;
  const crest = T.ears === 'sprout' || T.ears === 'flame' ? ''
    : `<g class="float"><path class="tw" d="${star4(cx, ty - 14, 9)}" fill="${gl}"/><path d="${star4(cx, ty - 14, 4.5)}" fill="#fff"/></g>`;
  return crown + crest;
}

/** The face an Orien shows for its mood. */
export function face(mood: Mood | undefined) {
  return mood === 'sleepy' || mood === 'asleep' ? 'asleep' : mood === 'hungry' || mood === 'missed' ? 'hungry' : 'happy';
}

/**
 * The whole creature as SVG markup (viewBox 0 0 200 210), standing on its
 * shadow. `close` draws only the head and body filling the frame, for small
 * faces in lists and beside messages. `portrait` frames the full creature
 * and its outfit at any level, including the tail, shadow and motion.
 * `expression` draws it as a sticker (stickers.ts): framed like a portrait
 * with room for the mood's props, on no glow, cut out with a white edge.
 */
export function drawOrien(seed: number, options: { stage?: Stage; evo?: Evo; mood?: Mood; eat?: boolean; close?: boolean; portrait?: boolean; still?: boolean; outfit?: Outfit | null; expression?: StickerMood } = {}) {
  const T = looks(seed), id = 'orien' + (++ids), stage = level(options.stage ?? 'Regular'), mood = face(options.mood);
  const evo = evoOf(options.evo);
  const close = !!options.close, k = close || options.portrait ? 1 : EVO_LIFT[evo][stage] ?? SCALE[stage] ?? 1;
  const [rx, ry, tk] = DIM[T.shape]!, cx = 100, cy = 186 - ry, ty = cy - ry * tk, fy = T.shape === 'bun' ? cy - 2 : cy - 6;
  const pal = T.pal, b = pal.b;
  const G: Geometry = { cx, cy, rx, ry, ty, fy, b, a: pal.a, gl: pal.g, id, seed: T.seed, little: stage === 'Visitor' };
  const body = bodyPath(T.shape, cx, cy, rx, ry);
  let defs = `<radialGradient id="${id}b" cx="36%" cy="28%" r="80%"><stop offset="0" stop-color="${mix(b, '#ffffff', .42)}"/><stop offset=".55" stop-color="${b}"/><stop offset="1" stop-color="${mix(b, '#000000', .28)}"/></radialGradient>`;
  if (pal.rare === 'prism') {
    const turn = options.still ? '' : '<animateTransform attributeName="gradientTransform" type="rotate" from="0 .5 .5" to="360 .5 .5" dur="8s" repeatCount="indefinite"/>';
    defs = `<linearGradient id="${id}b" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ffb3e1"/><stop offset=".25" stop-color="#ffe29a"/><stop offset=".5" stop-color="#9ff7d9"/><stop offset=".75" stop-color="#9fc4ff"/><stop offset="1" stop-color="#d6a8ff"/>${turn}</linearGradient>`;
  }
  defs += `<radialGradient id="${id}g"><stop offset="0" stop-color="${pal.g}" stop-opacity="${stage === 'Legend' ? .75 : evo === 2 ? .58 : evo === 1 ? .46 : .38}"/><stop offset="1" stop-color="${pal.g}" stop-opacity="0"/></radialGradient><clipPath id="${id}k"><path d="${body}"/></clipPath><linearGradient id="${id}c" x1="0" x2="1"><stop offset="0" stop-color="${pal.g}"/><stop offset="1" stop-color="${pal.g}" stop-opacity="0"/></linearGradient>`;
  let cosmic = '';
  if (pal.rare === 'cosmic') {
    const r = rng(T.seed + 3);
    for (let i = 0; i < 16; i++) cosmic += `<circle cx="${f1(cx + (r() - .5) * rx * 1.8)}" cy="${f1(cy + (r() - .5) * ry * 1.8)}" r="${f1(.8 + r() * 1.6)}" fill="#fff" opacity="${f1(.5 + r() * .5)}"/>`;
  }
  const dk = mix(b, '#000000', .2);
  const zz = !close && mood === 'asleep' ? [0, 1, 2].map(i => `<text class="zz" x="${cx + 34}" y="${ty + 6}" font-size="${14 + i * 3}" font-weight="700" fill="#cfd0ff">z</text>`).join('') : '';
  const radiant = !close && stage === 'Legend' ? [[-86, -20], [80, -60], [90, 30], [-60, -80]].map(([x, y], i) => `<path class="tw" style="animation-delay:${i * .45}s" d="${star4(cx + x!, cy + y!, 6)}" fill="#fff"/>`).join('') : '';
  const span = spanOf(T.shape, cx, cy, rx, ry);
  const wear = dress(options.outfit, { cx, cy, rx, ry, ty, fy, gl: pal.g, a: pal.a, eyes: T.eyes, little: G.little, id,
    span, still: !!options.still });
  // A sticker's face and props, for its mood. A face piece stays on.
  const masked = !!options.outfit?.face && PIECES[options.outfit.face]?.slot === 'face';
  const ex = options.expression && !close ? express(options.expression, { cx, cy, rx, ry, ty, fy, b, a: pal.a, gl: pal.g, eyes: T.eyes,
    little: G.little, masked, id, span, still: !!options.still }) : null;
  const limbs = [-1, 1].map(s => `<ellipse cx="${cx + s * 22}" cy="${cy + ry - 3}" rx="13" ry="8" fill="${dk}"/>`
    + (evo > 0 ? `<ellipse cx="${cx + s * 22}" cy="${cy + ry - 6}" rx="9" ry="2.4" fill="${evo === 2 ? pal.g : pal.a}" opacity=".85"/>` : '')
    + (ex?.arm && s < 0 ? ex.arm
      : `<ellipse cx="${cx + s * (rx - 3)}" cy="${cy + 12}" rx="${evo === 2 ? 10.5 : 9}" ry="${evo === 2 ? 14.5 : 13}" transform="rotate(${s * -24} ${cx + s * (rx - 3)} ${cy + 12})" fill="${dk}"/>`
      + (evo === 2 ? `<path d="M${cx + s * (rx - 10)},${cy + 10} L${cx + s * (rx + 4)},${cy + 13}" stroke="${pal.g}" stroke-width="2.4" stroke-linecap="round" opacity=".9"/>` : ''))).join('');
  const cheeks = [-1, 1].map(s => `<ellipse cx="${cx + s * 33}" cy="${fy + 10}" rx="8" ry="5" fill="#ff7fa6" opacity=".42"/>`).join('');
  // Center the pet horizontally. Fit the tallest accessory and widest
  // animation at rest so the frame never shifts as the pet moves.
  const hasBackOutfit = !!options.outfit?.back && !!PIECES[options.outfit.back];
  const hasHat = !!options.outfit?.hat && !!PIECES[options.outfit.hat];
  let view = '0 0 200 210';
  if (close || options.portrait || ex) {
    let top = Math.min(ty - 26, wear.top - 3), radius = Math.max(rx + 20, wear.radius);
    if (!close) {
      const ears = T.ears === 'bunny' ? 46 : T.ears === 'antenna' ? 36 : 30;
      const tail = T.tail === 'comet' ? rx * .82 + 66 : T.tail === 'none' ? 0 : 96;
      const evoSide = evo === 2 && !hasBackOutfit ? rx + 34 : 0;
      const evoTop = evo > 0 ? ears + (evo === 2 ? 18 : 10) : 0;
      radius = Math.max(radius, tail, evoSide, radiant ? 96 : 0);
      top = Math.min(top, ty - Math.max(ears, evoTop), radiant ? cy - 86 : Infinity, zz ? ty - 44 : Infinity) - 6;
      // Every mood's props, the white edge and the motion fit in a sticker,
      // and a wisp or leaf as far as it reaches on the widest bodies.
      if (ex) {
        radius = Math.max(radius, REACH.side, T.tail === 'wisp' || T.tail === 'leaf' ? rx * .82 + 46 : 0) + 7;
        top = Math.min(top, ty - REACH.top - 6) - 10;
      }
    } else if (evo > 0) {
      radius = Math.max(radius, rx + (evo === 2 && !hasBackOutfit ? 30 : 18));
      top = Math.min(top, ty - (evo === 2 ? 38 : 28));
    }
    const bottom = close ? cy + ry + 8 : 201; // include the ground shadow in portraits
    const side = Math.max(2 * radius, bottom - top);
    view = `${f1(cx - side / 2)} ${f1((top + bottom - side) / 2)} ${f1(side)} ${f1(side)}`;
  }
  const bodyStroke = evo === 2 ? ` stroke="${pal.g}" stroke-width="2.2" stroke-opacity=".7"` : evo === 1 ? ` stroke="${dk}" stroke-width="1.6" stroke-opacity=".55"` : '';
  const scene = `<g class="bod${ex ? ex.motion : ''}">${wear.back}${evoBack(T, G, evo, hasBackOutfit)}${close ? '' : tailOf(T, G, 'back') + evoTail(T, G, evo, 'back')}${earsOf(T, G)}${evoEars(T, G, evo)}${limbs}<path d="${body}" fill="url(#${id}b)"${bodyStroke}/>`
    + `<g clip-path="url(#${id}k)">${cosmic}${markOf(T, G)}${evoMark(T, G, evo)}<ellipse cx="${cx + rx * .3}" cy="${cy + ry * .75}" rx="${rx * .9}" ry="${ry * .45}" fill="#000" opacity=".12"/><ellipse cx="${cx - rx * .35}" cy="${cy - ry * .55}" rx="${rx * .28}" ry="${ry * .16}" fill="#fff" opacity=".3" transform="rotate(-25 ${cx - rx * .35} ${cy - ry * .55})"/>${ex ? ex.skin : ''}</g>`
    + `${ex ? ex.cheeks : cheeks}${ex ? ex.eyes : eyeSet(T, G, mood)}${ex ? ex.mouth : mouthOf(T, G, mood, !!options.eat)}${evoCrown(T, G, evo, hasHat)}${close ? '' : tailOf(T, G, 'front') + evoTail(T, G, evo, 'front')}${wear.front}${ex ? ex.front : ''}${zz}</g>${wear.over}${radiant}${ex ? ex.over : ''}`;
  return `<svg class="pet ${stage}${evo ? ' evo' + evo : ''} ${mood}${options.eat ? ' eat' : ''}${ex ? ' mood-' + options.expression : ''}" viewBox="${view}" aria-hidden="true"><defs>${defs}${wear.defs}${ex ? ex.defs : ''}</defs>`
    + `<g transform="translate(100 196) scale(${k}) translate(-100 -196)">`
    + (close ? '' : `${ex ? '' : `<ellipse class="glow" cx="${cx}" cy="${cy}" rx="98" ry="92" fill="url(#${id}g)"/>`}<ellipse cx="${cx}" cy="194" rx="${rx * .85}" ry="7" fill="#000" opacity="${ex ? '.22' : '.4'}"/>`)
    + `${ex ? cutOut(scene) : ''}${scene}</g></svg>`;
}

/** Half the body's width at height y, from its outline: for outfits to fit. */
function spanOf(shape: string, cx: number, cy: number, rx: number, ry: number) {
  const n = 96, p: (readonly [number, number])[] = [];
  for (let i = 0; i < n; i++) p.push(point(shape, cx, cy, rx, ry, i / n * Math.PI * 2 - Math.PI / 2));
  return (y: number) => {
    let most = 0;
    for (let i = 0; i < n; i++) {
      const [x1, y1] = p[i]!, [x2, y2] = p[(i + 1) % n]!;
      if ((y1 - y) * (y2 - y) > 0 || y1 === y2) continue;
      most = Math.max(most, Math.abs(x1 + (y - y1) / (y2 - y1) * (x2 - x1) - cx));
    }
    return most;
  };
}

// The egg's shell: narrower at the top, full at the bottom (viewBox 0 0 120 150).
const SHELL = 'M60 9C84 9 106 51 106 91C106 121 86 142 60 142C34 142 14 121 14 91C14 51 36 9 60 9Z';
/** Is (x, y) on the shell, `pad` inside its edge? */
function onShell(x: number, y: number, pad = 0) {
  const ry = y < 91 ? 82 - pad : 51 - pad;
  return ((x - 60) / (46 - pad)) ** 2 + ((y - 91) / ry) ** 2 < 1;
}
// Flecks in the shell, the same on every egg.
let flecks = '';
function fleckMarks() {
  if (flecks) return flecks;
  const r = rng(0x0e66);
  for (let n = 0; n < 34;) {
    const x = 14 + r() * 92, y = 9 + r() * 133, size = r(), fade = r();
    if (!onShell(x, y, 5)) continue;
    n++;
    flecks += n % 3 ? `<circle cx="${f1(x)}" cy="${f1(y)}" r="${f1(.4 + size * .5)}" fill="#5a46c0" opacity="${(.06 + fade * .08).toFixed(2)}"/>`
      : `<circle cx="${f1(x)}" cy="${f1(y)}" r="${f1(.35 + size * .4)}" fill="#fff" opacity="${(.4 + fade * .45).toFixed(2)}"/>`;
  }
  return flecks;
}
// Stars on a ring around the shell, seen from just above, so the line bends
// with the egg. Smaller towards the edges where the shell turns away.
const RING: [number, number, number][] = [[21, 103, 1.3], [33, 110, 1.9], [47, 107, 2.6], [63, 115, 2], [78, 111, 2.8], [91, 103, 1.8], [100, 94, 1.2]];
const SKY: [number, number, number][] = [[80, 46, 2], [33, 60, 1.6], [71, 24, 1.3], [92, 72, 1.2]];
// Light that drifts up around the egg: x, y, size, delay, shape.
const MOTES: [number, number, number, number, number][] = [[10, 118, 1.6, 0, 1], [108, 108, 1.2, 1.4, 0], [18, 64, 1, 2.6, 0], [104, 52, 2.4, .7, 1], [30, 26, 1.1, 3.4, 0], [94, 20, 1.4, 2, 0]];
const MOTE_TONES = ['#ffe2a8', '#ffb3e1', '#8ff0ff', '#ffffff'];

/** The egg before hatching (viewBox 0 0 120 150). It glows from inside
 *  with something alive, its pearl shell catching the light. States:
 *  idle, w1 w2 w3 (hatching, cracks spread), pop, and still: the small
 *  one for lists, with fewer, bolder details that read at avatar size. */
export function drawEgg(state = 'idle') {
  const id = 'egg' + (++ids), small = state === 'still', u = (k: string) => `url(#${id}${k})`;
  const stop = (at: number, color: string, opacity = 1) => `<stop offset="${at}" stop-color="${color}"${opacity < 1 ? ` stop-opacity="${opacity}"` : ''}/>`;
  const defs = `<clipPath id="${id}k"><path d="${SHELL}"/></clipPath>`
    // The shell: pearl where the light lands, deep violet where it turns away.
    + `<radialGradient id="${id}e" cx=".37" cy=".27" r=".86">${stop(0, '#fffefa')}${stop(.2, '#f7f1ff')}${stop(.46, '#e0d3ff')}${stop(.72, '#ab95f6')}${stop(.9, '#6e58cc')}${stop(1, '#4a37a8')}</radialGradient>`
    // Mother-of-pearl: the title's four colours washed over the shell.
    + `<linearGradient id="${id}o" x1="0" y1="0" x2="1" y2="1">${stop(0, '#ffe2a8')}${stop(.38, '#ffb3e1')}${stop(.68, '#b9a8ff')}${stop(1, '#8ff0ff')}</linearGradient>`
    // The light of what's inside, through the shell.
    + `<radialGradient id="${id}i" gradientUnits="userSpaceOnUse" cx="60" cy="94" r="44">${stop(0, '#fff3cf', .95)}${stop(.3, '#ffd08f', .6)}${stop(.62, '#ff9ad5', .22)}${stop(1, '#ff9ad5', 0)}</radialGradient>`
    // The side turned away from the light.
    + `<radialGradient id="${id}d" cx=".36" cy=".26" r=".92">${stop(0, '#2a1a72', 0)}${stop(.5, '#2a1a72', 0)}${stop(.8, '#2a1a72', .26)}${stop(1, '#2a1a72', .55)}</radialGradient>`
    // Shadow pooling at the bottom of the shell.
    + `<radialGradient id="${id}a" gradientUnits="userSpaceOnUse" cx="66" cy="152" r="56">${stop(0, '#24135f', .6)}${stop(.55, '#24135f', .18)}${stop(1, '#24135f', 0)}</radialGradient>`
    // The edge: warm where the key light grazes it, cool where light from behind wraps round.
    + `<linearGradient id="${id}r" gradientUnits="userSpaceOnUse" x1="22" y1="18" x2="100" y2="140">${stop(0, '#ffe2a8')}${stop(.32, '#ffb3e1')}${stop(.62, '#b9a8ff')}${stop(1, '#8ff0ff')}</linearGradient>`
    + `<radialGradient id="${id}s">${stop(0, '#fff', .95)}${stop(.45, '#fff', .45)}${stop(1, '#fff', 0)}</radialGradient>`
    // A band of colour that sweeps across now and then.
    + `<linearGradient id="${id}w">${stop(0, '#8ff0ff', 0)}${stop(.3, '#8ff0ff', .38)}${stop(.5, '#ffffff', .62)}${stop(.7, '#ffb3e1', .4)}${stop(1, '#ffe2a8', 0)}</linearGradient>`
    + `<radialGradient id="${id}h">${stop(0, '#ffd98a', small ? .5 : .8)}${stop(.5, '#ff9ad5', small ? .26 : .5)}${stop(.7, '#ff9ad5', small ? .1 : .28)}${stop(.86, '#b9a8ff', small ? .03 : .1)}${stop(1, '#b9a8ff', 0)}</radialGradient>`
    + `<radialGradient id="${id}x">${stop(0, '#fffaf0')}${stop(.28, '#ffe2a8', .85)}${stop(.6, '#ffb3e1', .3)}${stop(1, '#ffb3e1', 0)}</radialGradient>`
    + (small ? '' : `<radialGradient id="${id}g">${stop(0, '#ffb3e1', .42)}${stop(.5, '#b9a8ff', .16)}${stop(1, '#b9a8ff', 0)}</radialGradient>`
      + `<radialGradient id="${id}y" gradientUnits="userSpaceOnUse" cx="60" cy="82" r="76">${stop(.4, '#ffe2a8', .5)}${stop(.62, '#ffb3e1', .22)}${stop(1, '#b9a8ff', 0)}</radialGradient>`
      + `<radialGradient id="${id}c">${stop(0, '#000', .5)}${stop(1, '#000', 0)}</radialGradient>`);

  const halo = small ? `<ellipse class="eglow" cx="60" cy="86" rx="54" ry="60" fill="${u('h')}"/>`
    : `<ellipse class="eglow" cx="60" cy="84" rx="66" ry="72" fill="${u('h')}"/>`;
  // Soft rays turning slowly behind it, like the Orien sunrise.
  const rays = small ? '' : `<g class="rays" fill="${u('y')}">${Array.from({ length: 12 }, (_, i) => {
    const a = i * Math.PI / 6 + .13, r = i % 2 ? 64 : 76;
    // Three wedges, each narrower and fainter, so the edges are soft.
    return [.085, .05, .022].map((w, j) => `<path opacity="${[.22, .3, .45][j]}" d="M60,82L${f1(60 + Math.cos(a - w) * r)},${f1(82 + Math.sin(a - w) * r)}L${f1(60 + Math.cos(a + w) * r)},${f1(82 + Math.sin(a + w) * r)}Z"/>`).join('');
  }).join('')}</g>`;
  const ground = small ? '' : `<ellipse cx="60" cy="144" rx="50" ry="7" fill="${u('g')}"/><ellipse class="eshadow" cx="60" cy="143.5" rx="31" ry="4.6" fill="${u('c')}"/>`;
  const motes = small ? '' : `<g class="motes">${MOTES.map(([x, y, s, delay, sparkle], i) => {
    const tone = MOTE_TONES[i % MOTE_TONES.length]!, style = `style="animation-delay:${delay}s"`;
    return sparkle ? `<path class="mote" ${style} d="${star4(x, y, s * 1.8)}" fill="${tone}"/>` : `<circle class="mote" ${style} cx="${x}" cy="${y}" r="${s}" fill="${tone}"/>`;
  }).join('')}</g>`;
  // Gold stars on the shell, twinkling in turn.
  const stars = small ? '' : `<g class="sky"><path d="M${RING.map(([x, y]) => `${x},${y}`).join('L')}" stroke="#ffd98a" stroke-width=".5" fill="none" opacity=".4" stroke-linejoin="round"/>`
    + [...RING, ...SKY].map(([x, y, s], i) => s > 1.7
      ? `<path class="glint" style="animation-delay:${(i * .73 % 4).toFixed(2)}s" d="${star4(x, y, s * 1.5)}" fill="#ffe7ad"/>`
      : `<path d="${star4(x, y, s * 1.5)}" fill="#ffd98a" opacity=".75"/>`).join('') + '</g>';
  // The sparkle at its heart: light from inside, shining through.
  const heart = `<g class="heart"><circle cx="60" cy="84" r="${small ? 24 : 21}" fill="${u('x')}"/>`
    + (small ? '' : `<path d="M27,84L60,83L93,84L60,85ZM60,60L60.9,84L60,106L59.1,84Z" fill="#fff" opacity=".62"/>`)
    + `<path d="${star4(60, 84, small ? 19 : 14)}" fill="#fff"/>`
    + `<path d="${star4(60, 84, small ? 9 : 7.5)}" fill="#fff" opacity=".8" transform="rotate(45 60 84)"/>`
    + `<path d="${star4(60, 84, small ? 7 : 5)}" fill="#ffcf7a"/><circle cx="60" cy="84" r="1.8" fill="#fff"/></g>`;
  // Where it cracks: light leaks out through each line.
  const crack = (n: number, d: string) => `<path class="ck ck${n}" d="${d}" stroke="#ffd98a" stroke-width="5" opacity=".35" fill="none" stroke-linejoin="round" stroke-linecap="round"/>`
    + `<path class="ck ck${n}" d="${d}" stroke="#fff6dc" stroke-width="2.6" fill="none" stroke-linejoin="round" stroke-linecap="round"/>`
    + `<path class="ck ck${n}" d="${d}" stroke="#3b2a86" stroke-width="1" fill="none" stroke-linejoin="round" stroke-linecap="round"/>`;
  // When it hatches: a flash of light and a ring of sparks.
  const burst = small ? '' : `<g class="burst"><circle cx="60" cy="82" r="58" fill="${u('x')}"/>${Array.from({ length: 12 }, (_, i) => {
    const a = i * Math.PI / 6 + .26, inner = 30, outer = i % 2 ? 56 : 70, w = .05;
    return `<path d="M${f1(60 + Math.cos(a) * inner)},${f1(82 + Math.sin(a) * inner)}L${f1(60 + Math.cos(a - w) * (outer - 8))},${f1(82 + Math.sin(a - w) * (outer - 8))}L${f1(60 + Math.cos(a) * outer)},${f1(82 + Math.sin(a) * outer)}L${f1(60 + Math.cos(a + w) * (outer - 8))},${f1(82 + Math.sin(a + w) * (outer - 8))}Z" fill="${i % 2 ? '#ffe2a8' : '#fff'}"/>`;
  }).join('')}</g>`;

  return `<svg class="egg ${state}" viewBox="0 0 120 150" aria-hidden="true"><defs>${defs}</defs>${rays}${halo}${ground}`
    + `<g class="ef"><g class="eb"><path d="${SHELL}" fill="${u('e')}"/>`
    + `<g clip-path="${u('k')}">`
    // Mother-of-pearl turning slowly, as if the egg turned in the light.
    + `<circle class="opal" cx="60" cy="78" r="92" fill="${u('o')}" opacity="${small ? .2 : .26}"/>`
    + `<ellipse class="core" cx="60" cy="94" rx="44" ry="44" fill="${u('i')}"/>`
    + (small ? '' : fleckMarks())
    + `<rect x="10" y="5" width="100" height="140" fill="${u('d')}"/>`
    + `<rect x="10" y="80" width="100" height="70" fill="${u('a')}"/>`
    + `<g class="sheen"><rect x="-70" y="-30" width="${small ? 30 : 26}" height="210" fill="${u('w')}" transform="rotate(24 -40 75)"/></g>`
    + (small ? [[18, .2], [11, .25], [5, .55]] : [[16, .1], [10, .14], [5, .2], [2.2, .6]]).map(([w, o]) => `<path d="${SHELL}" fill="none" stroke="${u('r')}" stroke-width="${w}" opacity="${o}"/>`).join('')
    + stars + heart
    // Highlights: a soft window of light, its hot spot, and the light from behind on the far edge.
    + `<ellipse cx="41" cy="41" rx="11" ry="20" fill="${u('s')}" transform="rotate(-24 41 41)"/>`
    + `<ellipse cx="38.5" cy="33.5" rx="${small ? 4.4 : 3.3}" ry="${small ? 8 : 6.6}" fill="#fff" opacity=".95" transform="rotate(-24 38.5 33.5)"/>`
    + (small ? '' : `<path d="M95 56C100 67 102.5 79 103 90" stroke="#fff" stroke-width="1.5" stroke-linecap="round" fill="none" opacity=".4"/>`
      + `<path d="M101.5 106C98 121 86 133 70 137.5" stroke="#bff8ff" stroke-width="1.4" stroke-linecap="round" fill="none" opacity=".55"/>`)
    + `</g>`
    + (small ? '' : crack(1, 'M15 76L21 79.5L24.5 78L27 84L23.5 90L29 92L34.5 96.5L31 101.5L32.5 106L40 109L43.5 113') + crack(2, 'M105 68L100.5 73L96 75.5L98 80.5L100 86L94 88L89 91.5L92.5 96L91 101L84.5 104L82 108.5L84.5 114'))
    + (small ? '' : `<path class="eflash" d="${SHELL}" fill="#fffaf0" opacity="0"/>`)
    + `</g></g>${motes}${burst}</svg>`;
}
