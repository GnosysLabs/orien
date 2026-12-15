// How an Orien (the pet) looks, drawn by code from its seed. The Market
// keeps only the seed and the name; every app draws the same creature from
// it. Never reorder or change the draws below: that would change how every
// Orien already hatched looks.

export type Stage = 'Baby' | 'Young' | 'Grown' | 'Radiant';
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
  id: string; seed: number; baby: boolean };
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
  const k = G.baby ? 1.15 : 1;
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
    case 'freckles': return [[-34, 10], [-27, 16], [-38, 18], [34, 10], [27, 16], [38, 18]].map(([x, y]) => `<path d="${star4(cx + x!, G.fy + y!, 3.2)}" fill="#fff" opacity=".75"/>`).join('');
  }
  return '';
}

const SCALE: Record<Stage, number> = { Baby: .64, Young: .82, Grown: 1, Radiant: 1 };
let ids = 0;

/** The face an Orien shows for its mood. */
export function face(mood: Mood | undefined) {
  return mood === 'sleepy' || mood === 'asleep' ? 'asleep' : mood === 'hungry' || mood === 'missed' ? 'hungry' : 'happy';
}

/**
 * The whole creature as SVG markup (viewBox 0 0 200 210), standing on its
 * shadow. `close` draws only the head and body filling the frame, for small
 * faces in lists and beside messages.
 */
export function drawOrien(seed: number, options: { stage?: Stage; mood?: Mood; eat?: boolean; close?: boolean; still?: boolean } = {}) {
  const T = looks(seed), id = 'orien' + (++ids), stage = options.stage ?? 'Grown', mood = face(options.mood);
  const close = !!options.close, k = close ? 1 : SCALE[stage] ?? 1;
  const [rx, ry, tk] = DIM[T.shape]!, cx = 100, cy = 186 - ry, ty = cy - ry * tk, fy = T.shape === 'bun' ? cy - 2 : cy - 6;
  const pal = T.pal, b = pal.b;
  const G: Geometry = { cx, cy, rx, ry, ty, fy, b, a: pal.a, gl: pal.g, id, seed: T.seed, baby: stage === 'Baby' };
  const body = bodyPath(T.shape, cx, cy, rx, ry);
  let defs = `<radialGradient id="${id}b" cx="36%" cy="28%" r="80%"><stop offset="0" stop-color="${mix(b, '#ffffff', .42)}"/><stop offset=".55" stop-color="${b}"/><stop offset="1" stop-color="${mix(b, '#000000', .28)}"/></radialGradient>`;
  if (pal.rare === 'prism') {
    const turn = options.still ? '' : '<animateTransform attributeName="gradientTransform" type="rotate" from="0 .5 .5" to="360 .5 .5" dur="8s" repeatCount="indefinite"/>';
    defs = `<linearGradient id="${id}b" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ffb3e1"/><stop offset=".25" stop-color="#ffe29a"/><stop offset=".5" stop-color="#9ff7d9"/><stop offset=".75" stop-color="#9fc4ff"/><stop offset="1" stop-color="#d6a8ff"/>${turn}</linearGradient>`;
  }
  defs += `<radialGradient id="${id}g"><stop offset="0" stop-color="${pal.g}" stop-opacity="${stage === 'Radiant' ? .75 : .38}"/><stop offset="1" stop-color="${pal.g}" stop-opacity="0"/></radialGradient><clipPath id="${id}k"><path d="${body}"/></clipPath><linearGradient id="${id}c" x1="0" x2="1"><stop offset="0" stop-color="${pal.g}"/><stop offset="1" stop-color="${pal.g}" stop-opacity="0"/></linearGradient>`;
  let cosmic = '';
  if (pal.rare === 'cosmic') {
    const r = rng(T.seed + 3);
    for (let i = 0; i < 16; i++) cosmic += `<circle cx="${f1(cx + (r() - .5) * rx * 1.8)}" cy="${f1(cy + (r() - .5) * ry * 1.8)}" r="${f1(.8 + r() * 1.6)}" fill="#fff" opacity="${f1(.5 + r() * .5)}"/>`;
  }
  const dk = mix(b, '#000000', .2);
  const zz = !close && mood === 'asleep' ? [0, 1, 2].map(i => `<text class="zz" x="${cx + 34}" y="${ty + 6}" font-size="${14 + i * 3}" font-weight="700" fill="#cfd0ff">z</text>`).join('') : '';
  const radiant = !close && stage === 'Radiant' ? [[-86, -20], [80, -60], [90, 30], [-60, -80]].map(([x, y], i) => `<path class="tw" style="animation-delay:${i * .45}s" d="${star4(cx + x!, cy + y!, 6)}" fill="#fff"/>`).join('') : '';
  const limbs = [-1, 1].map(s => `<ellipse cx="${cx + s * 22}" cy="${cy + ry - 3}" rx="13" ry="8" fill="${dk}"/><ellipse cx="${cx + s * (rx - 3)}" cy="${cy + 12}" rx="9" ry="13" transform="rotate(${s * -24} ${cx + s * (rx - 3)} ${cy + 12})" fill="${dk}"/>`).join('');
  const cheeks = [-1, 1].map(s => `<ellipse cx="${cx + s * 33}" cy="${fy + 10}" rx="8" ry="5" fill="#ff7fa6" opacity=".42"/>`).join('');
  // Close up: the body and its ears fill a square frame.
  const side = 2 * rx + 40, middle = (ty - 26 + cy + ry + 8) / 2;
  const view = close ? `${f1(cx - side / 2)} ${f1(middle - side / 2)} ${side} ${side}` : '0 0 200 210';
  return `<svg class="pet ${stage} ${mood}${options.eat ? ' eat' : ''}" viewBox="${view}" aria-hidden="true"><defs>${defs}</defs>`
    + `<g transform="translate(100 196) scale(${k}) translate(-100 -196)">`
    + (close ? '' : `<ellipse class="glow" cx="${cx}" cy="${cy}" rx="98" ry="92" fill="url(#${id}g)"/><ellipse cx="${cx}" cy="194" rx="${rx * .85}" ry="7" fill="#000" opacity=".4"/>`)
    + `<g class="bod">${close ? '' : tailOf(T, G, 'back')}${earsOf(T, G)}${limbs}<path d="${body}" fill="url(#${id}b)"/>`
    + `<g clip-path="url(#${id}k)">${cosmic}${markOf(T, G)}<ellipse cx="${cx + rx * .3}" cy="${cy + ry * .75}" rx="${rx * .9}" ry="${ry * .45}" fill="#000" opacity=".12"/><ellipse cx="${cx - rx * .35}" cy="${cy - ry * .55}" rx="${rx * .28}" ry="${ry * .16}" fill="#fff" opacity=".3" transform="rotate(-25 ${cx - rx * .35} ${cy - ry * .55})"/></g>`
    + `${cheeks}${eyeSet(T, G, mood)}${mouthOf(T, G, mood, !!options.eat)}${close ? '' : tailOf(T, G, 'front')}${zz}</g>${radiant}</g></svg>`;
}

/** The egg before hatching (viewBox 0 0 120 150). */
export function drawEgg(state = 'idle') {
  const id = 'egg' + (++ids);
  return `<svg class="egg ${state}" viewBox="0 0 120 150" aria-hidden="true"><defs><radialGradient id="${id}e" cx="36%" cy="28%" r="78%"><stop offset="0" stop-color="#ffffff"/><stop offset=".45" stop-color="#efe8ff"/><stop offset=".8" stop-color="#bfaeff"/><stop offset="1" stop-color="#7d68d6"/></radialGradient><radialGradient id="${id}h" cx="50%" cy="55%" r="50%"><stop offset="0" stop-color="#ffd98a" stop-opacity=".85"/><stop offset=".5" stop-color="#ff9ad5" stop-opacity=".3"/><stop offset="1" stop-color="#ff9ad5" stop-opacity="0"/></radialGradient></defs>`
    + `<ellipse class="eglow" cx="60" cy="84" rx="60" ry="64" fill="url(#${id}h)"/>`
    + `<g class="eb"><path d="M60 8C92 8 108 62 108 92C108 122 86 142 60 142C34 142 12 122 12 92C12 62 28 8 60 8Z" fill="url(#${id}e)"/>`
    + `<g fill="#ffcf7a" opacity=".8"><circle cx="34" cy="96" r="3"/><circle cx="84" cy="108" r="2.4"/><circle cx="78" cy="56" r="2"/><circle cx="44" cy="122" r="2"/><circle cx="92" cy="84" r="3"/></g>`
    + `<path d="${star4(60, 82, 15)}" fill="#fff"/><path d="${star4(60, 82, 6)}" fill="#ffcf7a"/>`
    + `<path class="ck ck1" d="M24 74 L38 82 L32 92 L48 100 L42 110" stroke="#5a46b0" stroke-width="2.4" fill="none" stroke-linejoin="round"/>`
    + `<path class="ck ck2" d="M96 62 L84 74 L92 84 L76 94 L84 106 L70 114" stroke="#5a46b0" stroke-width="2.4" fill="none" stroke-linejoin="round"/>`
    + `<ellipse cx="42" cy="40" rx="9" ry="16" fill="#fff" opacity=".6" transform="rotate(-22 42 40)"/></g></svg>`;
}
