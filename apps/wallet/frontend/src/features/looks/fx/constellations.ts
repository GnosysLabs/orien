// Constellations: a starry sky where the real star patterns draw themselves,
// as in a planetarium. A figure's stars brighten, then hairlines of pearl and
// ice-blue light trace between them one at a time, a bright point running
// ahead of each line; the stars it reaches flare softly. The figure holds,
// its name appears beneath it, then it all fades while another begins
// elsewhere. The whole sky drifts slowly.
//
// Star positions are real (right ascension, declination, magnitude), shown
// as seen from Earth with north up and east to the left.
import { stamp, type Box, type Fx } from './engine.ts';
import { clamp, glow, hump, noise1, smooth } from './kit.ts';
import { cross, drawField, field, nameSpot, point, type Field } from './_sky.ts';

// --- The sky's figures -----------------------------------------------------------
// Each star: [right ascension (hours), declination (degrees), magnitude, tint].
// Lines: chains of star numbers, drawn in order.
type Figure = { name: string; stars: [number, number, number, string?][]; lines: number[][] };
const BLUE = '#cfdcff', WHITE = '#eef2ff';
const FIGURES: Figure[] = [
  { name: 'Orion', stars: [
    [5.919, 7.41, .5, '#ffb27a'], [5.418, 6.35, 1.64, BLUE], [5.533, -.3, 2.23, BLUE], [5.603, -1.2, 1.69, BLUE], [5.679, -1.94, 1.77, BLUE],
    [5.796, -9.67, 2.06, BLUE], [5.242, -8.2, .13, '#c4d6ff'], [5.585, 9.93, 3.39, BLUE], [6.039, 9.65, 4.1], [6.199, 14.21, 4.45],
    [5.906, 20.28, 4.4], [4.83, 6.96, 3.19], [4.843, 8.9, 4.35], [4.909, 10.15, 4.65], [4.853, 5.6, 3.69], [4.904, 2.44, 3.72],
    [4.976, 1.71, 4.47], [5.59, -5.91, 2.77, BLUE], [5.588, -5.39, 4], [5.59, -4.84, 4.6]],
    lines: [[7, 0, 4, 3, 2, 1, 7], [4, 5], [2, 6], [0, 8, 9, 10], [1, 11], [13, 12, 11, 14, 15, 16]] },
  { name: 'Ursa Major', stars: [
    [11.062, 61.75, 1.8, '#ffd6a0'], [11.031, 56.38, 2.37, WHITE], [11.897, 53.69, 2.44, WHITE], [12.257, 57.03, 3.3, WHITE],
    [12.9, 55.96, 1.77, WHITE], [13.399, 54.93, 2.23, WHITE], [13.792, 49.31, 1.86, BLUE], [13.42, 54.99, 4]],
    lines: [[6, 5, 4, 3, 0, 1, 2, 3]] },
  { name: 'Scorpius', stars: [
    [16.49, -26.43, 1.06, '#ff9a6e'], [16.091, -19.81, 2.6, BLUE], [16.006, -22.62, 2.3, BLUE], [15.981, -26.11, 2.9, BLUE],
    [15.948, -29.21, 3.9], [16.353, -25.59, 2.9, BLUE], [16.598, -28.22, 2.8, BLUE], [16.836, -34.29, 2.3, '#ffd8a8'],
    [16.864, -38.05, 3], [16.91, -42.36, 3.6], [17.203, -43.24, 3.3], [17.622, -43, 1.86, '#fff4e0'], [17.793, -40.13, 3],
    [17.708, -39.03, 2.4], [17.56, -37.1, 1.62, BLUE], [17.513, -37.3, 2.7, BLUE]],
    lines: [[1, 2, 3, 4], [2, 5, 0, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]] },
  { name: 'Cassiopeia', stars: [
    [.153, 59.15, 2.27, '#fff6e6'], [.675, 56.54, 2.24, '#ffcf9a'], [.945, 60.72, 2.47, BLUE], [1.43, 60.24, 2.68, WHITE], [1.907, 63.67, 3.37, BLUE]],
    lines: [[0, 1, 2, 3, 4]] },
  { name: 'Leo', stars: [
    [10.14, 11.97, 1.35, '#d6e2ff'], [10.122, 16.76, 3.5], [10.333, 19.84, 2, '#ffd9a6'], [10.278, 23.42, 3.4], [9.879, 26, 3.9, '#ffd9a6'],
    [9.764, 23.77, 3, '#fff0d0'], [11.235, 20.52, 2.6, WHITE], [11.818, 14.57, 2.1, WHITE], [11.237, 15.43, 3.3, WHITE]],
    lines: [[0, 1, 2, 3, 4, 5], [2, 6, 7, 8, 0], [6, 8]] },
  { name: 'Cygnus', stars: [
    [20.69, 45.28, 1.25, '#eef4ff'], [20.37, 40.26, 2.2, '#fff0d8'], [19.938, 35.08, 3.9], [19.512, 27.96, 3.1, '#ffcf8a'],
    [19.75, 45.13, 2.9, BLUE], [19.495, 51.73, 3.8], [19.285, 53.37, 3.8], [20.77, 33.97, 2.5, '#ffe0b0'], [21.216, 30.23, 3.2]],
    lines: [[0, 1, 2, 3], [6, 5, 4, 1, 7, 8]] },
  { name: 'Sagittarius', stars: [
    [18.097, -30.42, 3, '#ffe0b0'], [18.35, -29.83, 2.7, '#ffd8a8'], [18.403, -34.38, 1.8, BLUE], [18.466, -25.42, 2.8, '#ffe6c0'],
    [18.761, -26.99, 3.2, BLUE], [18.921, -26.3, 2, BLUE], [19.116, -27.67, 3.3, '#ffe0b0'], [19.044, -29.88, 2.6, WHITE], [18.294, -36.76, 3.1, '#ffc898']],
    lines: [[2, 0, 1, 3, 4, 5, 6, 7, 2], [1, 2], [1, 4], [4, 7], [2, 8]] },
  { name: 'Taurus', stars: [
    [4.599, 16.51, .85, '#ffb57a'], [4.478, 15.87, 3.4, WHITE], [4.33, 15.63, 3.65, '#ffe0b0'], [4.382, 17.54, 3.8, '#ffe0b0'],
    [4.477, 19.18, 3.5, '#ffe0b0'], [5.438, 28.61, 1.65, BLUE], [5.627, 21.14, 3, BLUE], [4.011, 12.49, 3.4, BLUE],
    [3.791, 24.105, 2.87, '#c6d6ff'], [3.819, 24.053, 3.6, '#c6d6ff'], [3.748, 24.113, 3.7, '#c6d6ff'], [3.764, 24.368, 3.9, '#c6d6ff'],
    [3.772, 23.948, 4.2, '#c6d6ff'], [3.753, 24.467, 4.3, '#c6d6ff']],
    lines: [[6, 0, 1, 2, 3, 4, 5], [2, 7]] },
  { name: 'Lyra', stars: [
    [18.616, 38.78, .03, '#dbe6ff'], [18.739, 39.67, 4.7], [18.746, 37.61, 4.3], [18.908, 36.9, 4.3], [18.982, 32.69, 3.25, BLUE], [18.835, 33.36, 3.5, BLUE]],
    lines: [[1, 0, 2, 3, 4, 5, 2]] },
  { name: 'Gemini', stars: [
    [7.577, 31.89, 1.58, '#e4ecff'], [7.755, 28.03, 1.14, '#ffcf98'], [6.629, 16.4, 1.93, WHITE], [6.732, 25.13, 3, '#ffe2b8'],
    [6.383, 22.51, 2.9, '#ffc898'], [6.248, 22.51, 3.3, '#ffc898'], [7.335, 21.98, 3.5, WHITE], [7.068, 20.57, 3.9, '#fff0d0'],
    [7.74, 24.4, 3.6], [7.186, 30.25, 4.4], [6.88, 33.96, 3.6], [7.429, 27.8, 3.8], [7.598, 26.9, 4.06], [6.755, 12.9, 3.4], [7.301, 16.54, 3.6], [6.483, 20.21, 4.1]],
    lines: [[0, 9, 3, 4, 5], [9, 10], [3, 15], [1, 12, 6, 7, 2], [6, 14, 13], [1, 8], [9, 11, 12]] },
];

// --- Setting a figure in the sky ---------------------------------------------------

type Star = { x: number; y: number; mag: number; tint: string; lit: number; order: number };
type Line = { a: number; b: number; at: number; len: number; dur: number };
type Shown = {
  fig: Figure; t0: number; sx: number; y: number; // sky x (drifts), screen y of the centre
  stars: Star[]; lines: Line[]; w: number; h: number;
  drawn: number; hold: number; fade: number; end: number;
};
type State = { rand: () => number; field: Field; shown: Shown[]; next: number; order: number[]; turn: number; k: number; drift: number; label: boolean };

// Each figure flattened onto the screen: east to the left, north up, then
// turned and scaled to fit the room it has.
function lay(fig: Figure, maxW: number, maxH: number, tilt: number, cap: number) {
  const ra0 = fig.stars.reduce((s, p) => s + p[0], 0) / fig.stars.length, dec0 = fig.stars.reduce((s, p) => s + p[1], 0) / fig.stars.length;
  const cos = Math.cos(dec0 * Math.PI / 180);
  const flat = fig.stars.map(([ra, dec]) => [-(ra - ra0) * 15 * cos, -(dec - dec0)] as [number, number]);
  // Find the turn (near upright) that lets it show biggest.
  let best = 0, bestScale = 0;
  for (let a = -15; a <= 15; a += 5) {
    const r = (a + tilt) * Math.PI / 180, c = Math.cos(r), s = Math.sin(r);
    let x0 = 1e9, x1 = -1e9, y0 = 1e9, y1 = -1e9;
    for (const [x, y] of flat) { const u = x * c - y * s, v = x * s + y * c; x0 = Math.min(x0, u); x1 = Math.max(x1, u); y0 = Math.min(y0, v); y1 = Math.max(y1, v); }
    const scale = Math.min(maxW / Math.max(1, x1 - x0), maxH / Math.max(1, y1 - y0)) * (1 - Math.abs(a) / 90);
    if (scale > bestScale) { bestScale = scale; best = a; }
  }
  const r = (best + tilt) * Math.PI / 180, c = Math.cos(r), s = Math.sin(r);
  const scale = Math.min(bestScale, cap);
  let pts = flat.map(([x, y]) => [(x * c - y * s) * scale, (x * s + y * c) * scale]);
  const xs = pts.map(p => p[0]!), ys = pts.map(p => p[1]!);
  const mx = (Math.min(...xs) + Math.max(...xs)) / 2, my = (Math.min(...ys) + Math.max(...ys)) / 2;
  pts = pts.map(([x, y]) => [x! - mx, y! - my]);
  return { pts, w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) };
}

function show(s: State, box: Box, t0: number, which?: number) {
  const { w, h } = box, r = s.rand;
  const fig = FIGURES[which ?? s.order[s.turn++ % s.order.length]!]!;
  // Room for a figure: most of the height, and a little over a quarter of
  // the width, so two fit side by side right of the name.
  const maxW = Math.min(w * .27, h * 1.1), maxH = h * (h < 110 ? .72 : .66);
  const laid = lay(fig, maxW, maxH, (r() - .5) * 16, maxH / 14);
  const stars: Star[] = fig.stars.map(([, , mag, tint], i) => ({ x: laid.pts[i]![0]!, y: laid.pts[i]![1]!, mag, tint: tint ?? WHITE, lit: 99, order: 0 }));
  // The lines, one after another, each taking longer the longer it is.
  const lines: Line[] = [];
  let at = 1.1;
  const order: number[] = [];
  for (const chain of fig.lines) {
    if (!order.includes(chain[0]!)) order.push(chain[0]!);
    for (let i = 0; i + 1 < chain.length; i++) {
      const a = chain[i]!, b = chain[i + 1]!, A = stars[a]!, B = stars[b]!;
      const len = Math.hypot(B.x - A.x, B.y - A.y), dur = .32 + len / (150 * s.k + 90);
      lines.push({ a, b, at, len, dur });
      if (!order.includes(b)) order.push(b);
      at += dur * .86;
    }
    at += .12;
  }
  // When each star is reached: a chain's first star as its line sets off,
  // the others as a line arrives. Stars no line touches come up at the start.
  stars.forEach((st, i) => {
    const from = lines.find(l => l.a === i)?.at ?? 99, to = lines.find(l => l.b === i);
    st.lit = Math.min(from, to ? to.at + to.dur * .92 : 99);
    if (st.lit > 90) st.lit = .6 + .04 * i;
    st.order = Math.max(0, order.indexOf(i));
  });
  const drawn = at, hold = 3.4 + r() * 1.2, fade = 2.4, end = drawn + hold + fade;

  // Where: figures take turns between two places right of the name, so the
  // one fading never sits under the one forming; each placed loosely within its own.
  const life = end, mid = t0 + life / 2, side = s.turn % 2;
  const left = w * (h < 110 ? .42 : .39), right = w * .97, slack = Math.max(0, (right - left) / 2 - laid.w);
  let bx = side ? right - laid.w / 2 - r() * slack : left + laid.w / 2 + r() * slack;
  // Keep clear of the figure still showing: the sky drifts, so compare where
  // both will be at the same moment.
  for (const o of s.shown) {
    if (o.t0 + o.end < t0) continue;
    const ox = o.sx - s.drift * mid, room = (o.w + laid.w) / 2 + 14 * s.k;
    if (side && bx < ox + room && ox < bx) bx = ox + room;
    if (!side && bx > ox - room && ox > bx) bx = ox - room;
  }
  const by = h * .5 + (r() - .5) * Math.max(0, h * .9 - laid.h - (s.label ? 22 * s.k : 0)) - (s.label ? 8 * s.k : 0);
  s.shown.push({ fig, t0, sx: bx + s.drift * mid, y: by, stars, lines, w: laid.w, h: laid.h, drawn, hold, fade, end });
}

// --- The effect -------------------------------------------------------------------

const constellations: Fx<State> = {
  warm: 2,
  setup(box, rand) {
    const k = clamp(Math.sqrt(box.w * box.h) / 427, .4, 1.25);
    const sky = field(box, rand, { key: 'constellations', faint: 24, mid: 2.6, bright: .12, band: 0, wrap: true, tint: 1, clouds: 4, clear: nameSpot(box) });
    // A shuffled order, always opening with Orion.
    const order = FIGURES.map((_, i) => i).slice(1);
    for (let i = order.length - 1; i > 0; i--) { const j = Math.floor(rand() * (i + 1)); [order[i], order[j]] = [order[j]!, order[i]!]; }
    order.unshift(0);
    const s: State = { rand, field: sky, shown: [], next: 0, order, turn: 0, k, drift: 2.2 * k, label: box.h >= 110 };
    // Open with one figure fully drawn (so the still frame shows it) and the
    // next one being traced.
    const warm = constellations.warm!;
    show(s, box, warm - 6.5);
    show(s, box, warm - 2.2);
    s.next = warm - 2.2 + gapFor(s, box);
    return s;
  },
  draw(ctx, s, box, t) {
    while (s.next < t) { show(s, box, s.next); s.next += gapFor(s, box); }
    s.shown = s.shown.filter(o => t < o.t0 + o.end);

    drawField(ctx, s.field, t, s.drift * t);
    for (const o of s.shown) figure(ctx, s, o, t);
    ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'source-over';
  },
};
export default constellations;

// The next figure starts while the last is holding, so one is always forming.
function gapFor(s: State, box: Box) {
  const last = s.shown[s.shown.length - 1]!;
  return last.drawn + last.hold * (box.w < 420 ? .9 : .45) + s.rand() * .8;
}

function figure(ctx: CanvasRenderingContext2D, s: State, o: Shown, t: number) {
  const a = t - o.t0, cx = o.sx - s.drift * t, cy = o.y;
  const out = 1 - smooth(o.drawn + o.hold, o.end, a);
  const k = s.k;
  ctx.globalCompositeOperation = 'lighter';

  // The lines: a soft glow under a fine hairline, pearl shading into ice-blue.
  const gx = ctx.createLinearGradient(cx - o.w / 2, cy - o.h / 2, cx + o.w / 2, cy + o.h / 2);
  gx.addColorStop(0, 'rgba(250,214,236,1)'); gx.addColorStop(.5, 'rgba(226,232,255,1)'); gx.addColorStop(1, 'rgba(190,226,255,1)');
  const shimmer = .9 + .1 * noise1(t * .7 + o.t0);
  ctx.beginPath();
  const tips: [number, number, number][] = [];
  for (const l of o.lines) {
    const p = smooth(0, 1, (a - l.at) / l.dur);
    if (p <= 0) continue;
    const A = o.stars[l.a]!, B = o.stars[l.b]!;
    const dx = (B.x - A.x) / l.len, dy = (B.y - A.y) / l.len;
    // Lines stop short of the stars, as on a star chart.
    const ga = gapOf(A, k), gb = gapOf(B, k), run = l.len - ga - gb;
    if (run <= 1) continue;
    const x0 = cx + A.x + dx * ga, y0 = cy + A.y + dy * ga, along = run * p;
    ctx.moveTo(x0, y0); ctx.lineTo(x0 + dx * along, y0 + dy * along);
    if (p < 1) tips.push([x0 + dx * along, y0 + dy * along, hump(p)]);
  }
  ctx.lineCap = 'round';
  ctx.strokeStyle = 'rgba(140,175,255,1)'; ctx.lineWidth = 3.4 * Math.max(.7, k);
  ctx.globalAlpha = .17 * out * shimmer; ctx.stroke();
  ctx.strokeStyle = gx; ctx.lineWidth = Math.max(.75, .95 * k);
  ctx.globalAlpha = .78 * out * shimmer; ctx.stroke();
  // Once it's drawn, a soft light runs over the whole figure, once.
  const run = (a - o.drawn - .4) / (o.lines.length * .26);
  if (run > 0 && run < 1) {
    const j = Math.min(o.lines.length - 1, Math.floor(run * o.lines.length)), l = o.lines[j]!, p = run * o.lines.length - j;
    const A = o.stars[l.a]!, B = o.stars[l.b]!;
    tips.push([cx + A.x + (B.x - A.x) * p, cy + A.y + (B.y - A.y) * p, .55 * Math.sqrt(hump(run))]);
  }
  // A bright point runs ahead of each line as it draws.
  for (const [x, y, strength] of tips) {
    stamp(ctx, glow('#bcd0ff', .1), x, y, 16 * k, .35 * strength * out);
    stamp(ctx, point('#e6eeff'), x, y, 10 * k, .9 * Math.min(1, strength * 2) * out);
  }

  // The stars: brighten in, flare as their line arrives, and twinkle.
  for (let i = 0; i < o.stars.length; i++) {
    const st = o.stars[i]!, x = cx + st.x, y = cy + st.y;
    // Faint at first, coming up one by one; full, with its glow and spikes,
    // once its line has reached it.
    const on = smooth(.05 * st.order, .8 + .05 * st.order, a) * out;
    if (on <= .003) continue;
    const reached = smooth(st.lit - .1, st.lit + .25, a);
    const bright = clamp((4.8 - st.mag) / 4.8, .12, 1), tw = .88 + .12 * noise1(t * 1.6 + i * 3.7 + o.t0);
    const size = (6 + 12 * bright) * k * (.8 + .2 * tw) * (.75 + .25 * reached);
    if (st.mag < 1.9) stamp(ctx, cross(st.tint), x, y, size * 2.6, on * reached * (.45 + .5 * bright) * tw);
    stamp(ctx, glow(st.tint, .05), x, y, size * 2.2, on * reached * .16 * bright);
    stamp(ctx, point(st.tint), x, y, size * 1.4, on * (.4 + .6 * reached) * (.6 + .4 * bright) * tw);
    // The flare when the line reaches it.
    const ping = a - st.lit;
    if (ping > 0 && ping < 1.2) stamp(ctx, glow('#d8e4ff', .08), x, y, (14 + 26 * ping) * k, .28 * (1 - ping / 1.2) * (1 - ping / 1.2) * out);
  }

  // Its name, small and spaced, once it's drawn.
  if (s.label) {
    const show = smooth(o.drawn - .3, o.drawn + 1, a) * out;
    if (show > .01) label(ctx, o.fig.name.toUpperCase(), cx, cy + o.h / 2 + 15 * k, show * .55, k);
  }
}

const gapOf = (st: Star, k: number) => (3 + 3.5 * clamp((4.8 - st.mag) / 4.8, .12, 1)) * k;

function label(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, alpha: number, k: number) {
  ctx.save();
  ctx.globalCompositeOperation = 'source-over';
  ctx.globalAlpha = alpha;
  ctx.font = `500 ${Math.round(9 + 1.5 * k)}px -apple-system, "Segoe UI", system-ui, sans-serif`;
  ctx.textBaseline = 'middle'; ctx.fillStyle = '#dfe6ff';
  // Letter-spaced by hand: every browser can do this.
  const space = 3.2 * k, widths = [...text].map(ch => ctx.measureText(ch).width);
  let at = x - (widths.reduce((s, v) => s + v, 0) + space * (text.length - 1)) / 2;
  [...text].forEach((ch, i) => { ctx.fillText(ch, at, y); at += widths[i]! + space; });
  ctx.restore();
}
