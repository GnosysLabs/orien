// A stray checkpoint ("Stray"), drawn by code from its seed and class: a
// small glowing crystal shard with a face, cracks that leak light and a
// glitch that flickers through it. Bosses are bigger: The Split has two
// heads, The Rewind carries a clock, The First Checkpoint is crowned,
// brighter and steady (it never glitches).

import type { BossKey, StrayLook } from './battle.ts';
import { CLASS_COLOURS } from './battle.ts';

type Point = [number, number];
const f1 = (n: number) => n.toFixed(1);
const pts = (list: Point[]) => list.map(([x, y]) => f1(x) + ',' + f1(y)).join(' ');

function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = a + 0x6D2B79F5 | 0;
    let t = Math.imul(a ^ a >>> 15, 1 | a);
    t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
    return ((t ^ t >>> 14) >>> 0) / 4294967296;
  };
}
export function mix(from: string, to: string, k: number) {
  const parts = (x: string) => [1, 3, 5].map(i => parseInt(x.slice(i, i + 2), 16));
  const a = parts(from), b = parts(to);
  return '#' + a.map((v, i) => Math.round(v + (b[i]! - v) * k).toString(16).padStart(2, '0')).join('');
}

type Shard = { outline: Point[]; ridge: Point[]; cx: number; top: number; bottom: number; w: number; skew: number };
/** A pointed crystal: a tip, two shoulders, a waist and a point below. */
function shard(r: () => number, cx: number, top: number, bottom: number, w: number, skew: number): Shard {
  const h = bottom - top, y = (k: number) => top + h * k;
  const outline: Point[] = [
    [cx + skew, top],
    [cx + w * (.5 + r() * .08), y(.2 + r() * .08)],
    [cx + w * (.5 + r() * .05), y(.56 + r() * .06)],
    [cx + w * (.3 + r() * .08), y(.86 + r() * .04)],
    [cx + skew * .2, bottom],
    [cx - w * (.32 + r() * .08), y(.88 + r() * .04)],
    [cx - w * (.52 + r() * .05), y(.54 + r() * .06)],
    [cx - w * (.5 + r() * .08), y(.24 + r() * .08)],
  ];
  const ridge: Point[] = [[cx + skew, top], [cx + skew * .6 + w * .04, y(.32)], [cx + skew * .4 - w * .03, y(.62)], [cx + skew * .2, bottom]];
  return { outline, ridge, cx, top, bottom, w, skew };
}

/** A crack from a point on the edge, zigzagging into the crystal. */
function crack(r: () => number, from: Point, toward: Point, steps = 3): Point[] {
  const out: Point[] = [from];
  for (let i = 1; i <= steps; i++) {
    const k = i / (steps + 1.4);
    const x = from[0] + (toward[0] - from[0]) * k + (r() - .5) * 9;
    const y = from[1] + (toward[1] - from[1]) * k + (r() - .5) * 7;
    out.push([x, y]);
  }
  return out;
}

let ids = 0;
function body(s: Shard, colour: string, id: string, r: () => number, options: { bright?: boolean; glitch?: boolean }) {
  const c = colour, light = options.bright ? .32 : .12;
  const [tip, sr, mr, br, base, bl, ml, sl] = s.outline as [Point, Point, Point, Point, Point, Point, Point, Point];
  const [, r1, r2] = s.ridge as [Point, Point, Point, Point];
  const left = [tip, r1, r2, base, bl, ml, sl];
  const right = [tip, sr, mr, br, base, r2, r1];
  const edge = mix(c, '#14101f', .62);
  let out = `<polygon points="${pts(s.outline)}" fill="${mix(c, '#1c1830', .32)}" stroke="${edge}" stroke-width="2.2" stroke-linejoin="round"/>`;
  out += `<polygon points="${pts(left)}" fill="${mix(c, '#ffffff', light)}"/>`;
  out += `<polygon points="${pts(right)}" fill="${mix(c, '#191428', .38)}"/>`;
  out += `<polygon points="${pts([tip, sl, r1])}" fill="${mix(c, '#ffffff', light + .3)}"/>`;
  out += `<polygon points="${pts([mr, br, r2])}" fill="${mix(c, '#140f22', .5)}"/>`;
  out += `<polygon points="${pts([bl, base, r2])}" fill="${mix(c, '#191428', .2)}"/>`;
  // Light from inside, and the ridge's shine.
  out += `<g clip-path="url(#${id}k)"><ellipse cx="${f1(s.cx)}" cy="${f1((s.top + s.bottom) / 2 + 4)}" rx="${f1(s.w * .42)}" ry="${f1((s.bottom - s.top) * .3)}" fill="url(#${id}i)"/></g>`;
  out += `<polyline points="${pts([tip, r1, r2])}" fill="none" stroke="#ffffff" stroke-opacity=".45" stroke-width="1.2" stroke-linecap="round"/>`;
  // Cracks leaking light.
  const cracks = [crack(r, [mr[0] - 1, mr[1] - 6], [s.cx, s.top + (s.bottom - s.top) * .3]), crack(r, [bl[0] + 2, bl[1] - 3], [s.cx + s.w * .1, s.top + (s.bottom - s.top) * .62], 2)];
  for (const line of cracks) {
    out += `<polyline class="leak" points="${pts(line)}" fill="none" stroke="${c}" stroke-width="5" stroke-opacity=".45" stroke-linecap="round" stroke-linejoin="round"/>`;
    out += `<polyline points="${pts(line)}" fill="none" stroke="${mix(c, '#ffffff', .7)}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>`;
  }
  // A glitch: a slice of the crystal, shifted and flickering.
  if (options.glitch) {
    const y = s.top + (s.bottom - s.top) * (.3 + r() * .45);
    out += `<g class="glitch" clip-path="url(#${id}s)"><polygon points="${pts(s.outline)}" transform="translate(${f1(3 + r() * 3)} 0)" fill="${mix(c, '#ffffff', .45)}" opacity=".75"/></g>`;
    out = out.replace(`<g class="glitch"`, `<clipPath id="${id}s"><rect x="0" y="${f1(y)}" width="200" height="${f1(3 + r() * 3)}"/></clipPath><g class="glitch"`);
  }
  return out;
}

function face(cx: number, y: number, spread: number, k: number, asleep: boolean, r: () => number, pupil: string) {
  let out = '';
  for (const side of [-1, 1]) {
    const x = cx + side * spread;
    if (asleep) {
      out += `<path d="M${f1(x - 5 * k)},${f1(y)} Q${f1(x)},${f1(y + 4.5 * k)} ${f1(x + 5 * k)},${f1(y)}" stroke="#1c1628" stroke-width="${f1(2.2 * k)}" fill="none" stroke-linecap="round"/>`;
      continue;
    }
    const rx = (4.4 + r() * .6) * k, ry = (5.4 + r() * .8) * k;
    out += `<g class="eye"><ellipse cx="${f1(x)}" cy="${f1(y)}" rx="${f1(rx)}" ry="${f1(ry)}" fill="#fff"/>`
      + `<ellipse cx="${f1(x + 1.1 * k)}" cy="${f1(y + .9 * k)}" rx="${f1(rx * .55)}" ry="${f1(ry * .6)}" fill="${pupil}"/>`
      + `<circle cx="${f1(x - .4 * k)}" cy="${f1(y - 1.6 * k)}" r="${f1(1.3 * k)}" fill="#fff"/></g>`;
  }
  out += [-1, 1].map(side => `<ellipse cx="${f1(cx + side * (spread + 6 * k))}" cy="${f1(y + 7 * k)}" rx="${f1(3.4 * k)}" ry="${f1(2 * k)}" fill="#ff8fb4" opacity=".55"/>`).join('');
  out += asleep
    ? `<path d="M${f1(cx - 2.4 * k)},${f1(y + 8 * k)} h${f1(4.8 * k)}" stroke="#1c1628" stroke-width="${f1(1.6 * k)}" stroke-linecap="round"/>`
    : `<path d="M${f1(cx - 3.6 * k)},${f1(y + 7 * k)} q${f1(1.8 * k)},${f1(2.6 * k)} ${f1(3.6 * k)},0 q${f1(1.8 * k)},${f1(2.6 * k)} ${f1(3.6 * k)},0" stroke="#1c1628" stroke-width="${f1(1.5 * k)}" fill="none" stroke-linecap="round" stroke-linejoin="round"/>`;
  return out;
}

/** Small loose splinters that float beside it. */
function splinters(r: () => number, c: string, around: Shard, count = 3) {
  let out = '';
  for (let i = 0; i < count; i++) {
    const side = i % 2 ? 1 : -1;
    const x = around.cx + side * (around.w * .5 + 3 + r() * 5), y = around.top + (around.bottom - around.top) * (.3 + r() * .5);
    const s = 2.6 + r() * 2.4, turn = r() * Math.PI, cos = Math.cos(turn), sin = Math.sin(turn);
    // Turned here, not with a transform attribute: the CSS animation would replace it.
    const at = ([dx, dy]: Point): Point => [x + dx * cos - dy * sin, y + dx * sin + dy * cos];
    out += `<polygon class="bit" style="animation-delay:${f1(-r() * 3)}s" points="${pts([[0, -s * 1.6], [s, 0], [0, s * 1.1], [-s * .8, 0]].map(p => at(p as Point)))}" fill="${mix(c, '#ffffff', .35)}" opacity=".85"/>`;
  }
  return out;
}

const defs = (id: string, c: string, outline: Point[], bright: boolean) =>
  `<radialGradient id="${id}i"><stop offset="0" stop-color="#ffffff" stop-opacity="${bright ? .8 : .55}"/><stop offset=".45" stop-color="${c}" stop-opacity=".55"/><stop offset="1" stop-color="${c}" stop-opacity="0"/></radialGradient>`
  + `<radialGradient id="${id}g"><stop offset="0" stop-color="${c}" stop-opacity="${bright ? .42 : .26}"/><stop offset="1" stop-color="${c}" stop-opacity="0"/></radialGradient>`
  + `<clipPath id="${id}k"><polygon points="${pts(outline)}"/></clipPath>`;

const zz = (x: number, y: number) => [0, 1, 2].map(i => `<text class="zz" x="${x}" y="${y}" font-size="${11 + i * 3}" font-weight="700" fill="#cfd0ff">z</text>`).join('');

/** The SVG of one Stray. Bosses draw in the same 120 × 120 box, larger shapes. */
export function drawStray(look: StrayLook, asleep = false): string {
  const r = rng(look.seed || 1), c = CLASS_COLOURS[look.class] ?? '#9fb4d8', id = 'stray' + (++ids);
  const boss: BossKey | null = look.boss;
  const pupil = mix(c, '#120c1c', .82);
  let art = '', glow = '', outline: Point[] = [];
  if (boss === 'split') {
    const base = shard(r, 60, 66, 112, 64, 0);
    const left = shard(r, 38, 14, 84, 40, -7), right = shard(r, 82, 10, 84, 42, 7);
    const other = mix(c, '#ff8a5c', .45);
    outline = base.outline;
    art = body(base, c, id + 'a', r, { glitch: !asleep })
      + body(left, c, id + 'b', r, { glitch: !asleep }) + face(38, 50, 8.5, .9, asleep, r, pupil)
      + body(right, other, id + 'c', r, { glitch: false }) + face(82, 48, 8.5, .9, asleep, r, mix(other, '#120c1c', .82));
    glow = defs(id + 'a', c, base.outline, false) + defs(id + 'b', c, left.outline, false) + defs(id + 'c', other, right.outline, false);
    art += splinters(r, c, base, 2);
  } else if (boss === 'rewind') {
    const s = shard(r, 60, 16, 108, 60, 2);
    outline = s.outline;
    // A clock ring behind it, ticking backwards.
    let ring = `<circle cx="60" cy="62" r="52" fill="none" stroke="${c}" stroke-opacity=".5" stroke-width="2"/>`;
    for (let i = 0; i < 12; i++) {
      const a = i * Math.PI / 6, x = 60 + Math.cos(a) * 52, y = 62 + Math.sin(a) * 52;
      ring += `<line x1="${f1(x)}" y1="${f1(y)}" x2="${f1(60 + Math.cos(a) * (i % 3 ? 48 : 45))}" y2="${f1(62 + Math.sin(a) * (i % 3 ? 48 : 45))}" stroke="${c}" stroke-opacity=".7" stroke-width="${i % 3 ? 1.4 : 2.4}" stroke-linecap="round"/>`;
    }
    ring += `<path d="M14,40 A50,50 0 0 1 42,13" stroke="${mix(c, '#ffffff', .4)}" stroke-width="3" fill="none" stroke-linecap="round"/><path d="M36,9 L43,13 L38,20" stroke="${mix(c, '#ffffff', .4)}" stroke-width="3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>`;
    art = `<g class="ring">${ring}</g>` + body(s, c, id, r, { glitch: !asleep }) + face(60, 52, 11, 1.1, asleep, r, pupil)
      + `<circle cx="60" cy="82" r="9" fill="${mix(c, '#140f22', .55)}" stroke="${mix(c, '#ffffff', .5)}" stroke-width="1.4"/>`
      + `<g class="hands"><line x1="60" y1="82" x2="60" y2="75.5" stroke="#fff" stroke-width="1.8" stroke-linecap="round"/><line x1="60" y1="82" x2="64.5" y2="84" stroke="#fff" stroke-width="1.4" stroke-linecap="round"/></g>`
      + splinters(r, c, s, 3);
  } else if (boss === 'first_checkpoint') {
    const s = shard(r, 60, 24, 110, 66, 0);
    outline = s.outline;
    let crown = '';
    for (let i = 0; i < 5; i++) {
      const x = 36 + i * 12, lift = i === 2 ? 0 : i % 2 ? 5 : 9, h = i === 2 ? 15 : 11;
      crown += `<polygon points="${pts([[x, 8 + lift], [x + 4, 8 + lift + h * .6], [x, 8 + lift + h], [x - 4, 8 + lift + h * .6]])}" fill="${mix('#ffe9a8', c, .3)}" stroke="${mix(c, '#5b3c0c', .5)}" stroke-width="1"/>`;
    }
    art = `<ellipse class="halo" cx="60" cy="64" rx="56" ry="50" fill="url(#${id}g)"/>` + `<g class="crown">${crown}</g>`
      + body(s, c, id, r, { bright: true }) + face(60, 64, 12, 1.15, asleep, r, pupil);
  } else {
    const w = 46 + r() * 14, top = 18 + r() * 10, skew = (r() - .5) * 10;
    const s = shard(r, 60, top, 104, w, skew);
    outline = s.outline;
    art = body(s, c, id, r, { glitch: !asleep }) + face(60 + skew * .3, top + (104 - top) * .5, w * .19, 1, asleep, r, pupil) + splinters(r, c, s, 3);
  }
  const ground = `<ellipse cx="60" cy="113" rx="34" ry="5" fill="#000" opacity=".32"/><ellipse cx="60" cy="62" rx="58" ry="52" fill="url(#${id}g)"/>`;
  const top = Math.min(...outline.map(([, y]) => y));
  return `<svg class="stray${boss ? ' boss ' + boss : ''}${asleep ? ' asleep' : ''}" viewBox="0 0 120 120" aria-hidden="true"><defs>${defs(id, c, outline, boss === 'first_checkpoint')}${glow}</defs>`
    + `${ground}<g class="float">${art}</g>${asleep ? zz(92, Math.max(16, top + 4)) : ''}</svg>`;
}
