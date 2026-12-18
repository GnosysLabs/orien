// Nebula: glowing clouds of cosmic gas in deep space, like a Hubble image
// that's slowly alive. Three depths drift past at different speeds as if the
// camera were gliding: a wide violet and blue haze far back, the bright gas in
// the middle (magenta, with teal where the gas is hotter and gold at its
// densest), and dark lanes of dust in front with light catching their edges.
// The middle gas billows and churns as it drifts. Stars sit behind it all,
// a few bright ones in front, flaring and twinkling.
import { seeded, stamp, type Fx } from './engine.ts';
import { clamp, count, flare, noise1, noise3, smooth, spark } from './kit.ts';
import { clear, field, present, type Field } from './_light.ts';

// --- Cloud tiles ------------------------------------------------------------------
// Smooth noise that wraps around a square tile, so a layer can drift forever
// with no seam and no reset. Worked out once, kept as plain numbers.
const T = 256, MASK = T - 1;

/** Value noise layered in octaves, `cells` across at the first, wrapping at T. */
function wrapping(rand: () => number, cells: number, octaves: number, fall = .5) {
  const out = new Float32Array(T * T);
  let amp = 1, norm = 0;
  for (let o = 0; o < octaves; o++, cells *= 2, amp *= fall) {
    const n = Math.min(cells, T), lattice = new Float32Array(n * n).map(() => rand() * 2 - 1);
    // Where each column and row falls between lattice points, and how far.
    const i0 = new Int32Array(T), i1 = new Int32Array(T), wt = new Float32Array(T);
    for (let x = 0; x < T; x++) {
      const g = x * n / T, i = Math.floor(g), f = g - i;
      i0[x] = i % n; i1[x] = (i + 1) % n; wt[x] = f * f * f * (f * (f * 6 - 15) + 10);
    }
    for (let y = 0; y < T; y++) {
      const r0 = i0[y]! * n, r1 = i1[y]! * n, v = wt[y]!;
      for (let x = 0; x < T; x++) {
        const a = i0[x]!, b = i1[x]!, u = wt[x]!;
        const top = lattice[r0 + a]! + (lattice[r0 + b]! - lattice[r0 + a]!) * u;
        const bottom = lattice[r1 + a]! + (lattice[r1 + b]! - lattice[r1 + a]!) * u;
        out[y * T + x] = out[y * T + x]! + (top + (bottom - top) * v) * amp;
      }
    }
    norm += amp;
  }
  for (let i = 0; i < out.length; i++) out[i] = out[i]! / norm;
  return out;
}

type Tiles = { far: Float32Array; gas: Float32Array; dust: Float32Array };
let tiles: Tiles | null = null;
function clouds(): Tiles {
  if (tiles) return tiles;
  const rand = seeded(0x9eb01a);
  // Far haze: [glow, hue].
  const haze = wrapping(rand, 2, 5), hazeHue = wrapping(rand, 2, 3);
  // Middle gas: [density, hue]. Puffy clouds, threaded with brighter filaments.
  const body0 = wrapping(rand, 3, 6, .5), threads0 = wrapping(rand, 4, 5), hue = wrapping(rand, 2, 4);
  // Swirl it: read the clouds through a slow, smooth push, so they flow in
  // wisps instead of sitting in lumps.
  const pushX = wrapping(rand, 3, 3), pushY = wrapping(rand, 3, 3);
  const swirl = (src: Float32Array, k: number) => {
    const out = new Float32Array(T * T);
    for (let y = 0; y < T; y++) for (let x = 0; x < T; x++) {
      const i = y * T + x, u = x + pushX[i]! * k, v = y + pushY[i]! * k;
      const x0 = Math.floor(u), y0 = Math.floor(v), fx = u - x0, fy = v - y0;
      const a = (y0 & MASK) * T, b = ((y0 + 1) & MASK) * T, c = x0 & MASK, d = (x0 + 1) & MASK;
      const top = src[a + c]! + (src[a + d]! - src[a + c]!) * fx, bottom = src[b + c]! + (src[b + d]! - src[b + c]!) * fx;
      out[i] = top + (bottom - top) * fy;
    }
    return out;
  };
  const body = swirl(body0, 26), threads = swirl(threads0, 26);
  // Dust: thin dark lanes and a few thicker clouds.
  const lanes = swirl(wrapping(rand, 3, 6, .5), 22), blots = swirl(wrapping(rand, 2, 5), 22);
  const far = new Float32Array(T * T * 2), gas = new Float32Array(T * T * 3), dust = new Float32Array(T * T);
  const dens = new Float32Array(T * T);
  for (let i = 0; i < T * T; i++) {
    far[i * 2] = smooth(-.55, .7, haze[i]!);
    far[i * 2 + 1] = smooth(-.4, .4, hazeHue[i]!);
    const thread = Math.pow(1 - Math.abs(threads[i]!), 5), cloud = smooth(-.08, .5, body[i]!);
    dens[i] = Math.min(1, cloud * (.4 + .6 * thread) + .35 * thread * smooth(-.6, 0, body[i]!));
    gas[i * 3 + 1] = smooth(-.45, .45, hue[i]!);
    dust[i] = Math.max(smooth(.72, .95, 1 - Math.abs(lanes[i]!)) * .95, smooth(.2, .6, blots[i]!) * .85);
  }
  // Where the gas thickens sharply, its edge is lit up (as where starlight
  // eats into a cloud): kept as a third number.
  for (let y = 0; y < T; y++) for (let x = 0; x < T; x++) {
    const i = y * T + x;
    const dx = dens[y * T + ((x + 1) & MASK)]! - dens[y * T + ((x - 1) & MASK)]!;
    const dy = dens[((y + 1) & MASK) * T + x]! - dens[((y - 1) & MASK) * T + x]!;
    gas[i * 3] = dens[i]!;
    gas[i * 3 + 2] = smooth(.02, .12, Math.hypot(dx, dy)) * dens[i]!;
  }
  tiles = { far, gas, dust };
  return tiles;
}

// Colour of the middle gas, by its hue (magenta through violet and blue to
// teal) and its density (faint and deep, to bright, to a hot gold-white core).
const HUES = 16, SHADES = 48;
const PALETTE = new Float32Array(HUES * SHADES * 3);
{
  const hues: [number, number, number, number][] = [[0, 1, .1, .52], [.35, .52, .08, 1], [.65, .1, .3, 1], [1, .04, .85, .72]];
  for (let i = 0; i < HUES; i++) {
    const k = i / (HUES - 1);
    let j = 0;
    while (j < hues.length - 2 && hues[j + 1]![0] < k) j++;
    const a = hues[j]!, b = hues[j + 1]!, u = smooth(a[0], b[0], k);
    const base = [a[1] + (b[1] - a[1]) * u, a[2] + (b[2] - a[2]) * u, a[3] + (b[3] - a[3]) * u];
    for (let d = 0; d < SHADES; d++) {
      const v = d / (SHADES - 1), light = Math.pow(v, 1.5), hot = smooth(.85, 1, v) * .7;
      const o = (i * SHADES + d) * 3;
      PALETTE[o] = light * (base[0]! + (1 - base[0]!) * hot * .85);
      PALETTE[o + 1] = light * (base[1]! + (.78 - base[1]!) * hot * .85);
      PALETTE[o + 2] = light * (base[2]! + (.5 - base[2]!) * hot * .85);
    }
  }
}

// --- The effect ---------------------------------------------------------------------
const WARP_W = 32, WARP_H = 12; // the churn and the far haze, worked out coarse and smoothed

type Star = { x: number; y: number; size: number; light: number; seed: number; tint: string };
type State = {
  f: Field; mask: Float32Array;
  /** Per frame: how the gas is pushed about, and how bright it glows, on a coarse grid. */
  wx: Float32Array; wy: Float32Array; glowing: Float32Array; hr: Float32Array; hg: Float32Array; hb: Float32Array;
  stars: Star[]; bright: Star[]; seed: number;
};

// CSS px per texel for each depth, and how fast each drifts (CSS px a second).
const DEPTH = { stars: .25, far: .45, gas: 1, dust: 1.5 };

/** Bilinear read of a wrapping tile with `n` numbers per texel. */
function read(tile: Float32Array, n: number, u: number, v: number, out: Float32Array) {
  const x0 = Math.floor(u), y0 = Math.floor(v), fx = u - x0, fy = v - y0;
  const a = ((y0 & MASK) * T + (x0 & MASK)) * n, b = ((y0 & MASK) * T + ((x0 + 1) & MASK)) * n;
  const c = (((y0 + 1) & MASK) * T + (x0 & MASK)) * n, d = (((y0 + 1) & MASK) * T + ((x0 + 1) & MASK)) * n;
  for (let k = 0; k < n; k++) {
    const top = tile[a + k]! + (tile[b + k]! - tile[a + k]!) * fx, bottom = tile[c + k]! + (tile[d + k]! - tile[c + k]!) * fx;
    out[k] = top + (bottom - top) * fy;
  }
}

const nebula: Fx<State> = {
  warm: 5,
  fps: 30,
  setup(box, rand) {
    const { w, h } = box;
    clouds();
    const f = field(box, clamp(w / 240, 2.2, 3.2));
    // Quieter behind the avatar and name; a little dimmer at the very edges.
    const mask = new Float32Array(f.bw * f.bh);
    for (let y = 0; y < f.bh; y++) for (let x = 0; x < f.bw; x++) {
      const cx = (x + .5) * f.sx, cy = (y + .5) * f.sy;
      const dx = (cx - Math.min(w * .2, 170)) / Math.min(w * .3, 220), dy = (cy - h * .5) / (h * .36);
      mask[y * f.bw + x] = 1 - .5 * Math.exp(-(dx * dx + dy * dy));
    }
    const stars: Star[] = Array.from({ length: count(box, 9, 20, 160) }, () => ({
      x: rand() * w, y: rand() * h, size: 1.2 + Math.pow(rand(), 4) * 3, light: .25 + rand() * .75, seed: rand() * 100,
      tint: rand() < .3 ? '#ffd9b0' : rand() < .5 ? '#cfe0ff' : '#ffffff',
    }));
    const bright: Star[] = Array.from({ length: Math.max(2, Math.round(w * h / 60000 * box.dense)) }, (_, i) => ({
      x: (.3 + .65 * rand()) * w, y: rand() * h, size: 26 + rand() * 18, light: .7 + rand() * .3, seed: rand() * 100,
      tint: i % 2 ? '#ffe6b8' : '#bcd4ff',
    }));
    return {
      f, mask, stars, bright, seed: rand() * 50,
      ...Object.fromEntries(['wx', 'wy', 'glowing', 'hr', 'hg', 'hb'].map(k => [k, new Float32Array((WARP_W + 1) * (WARP_H + 1))])) as Pick<State, 'wx' | 'wy' | 'glowing' | 'hr' | 'hg' | 'hb'>,
    };
  },
  draw(ctx, s, box, t) {
    const { w, h } = box, f = s.f, { bw, bh, sx, sy, rgb } = f, tl = clouds();
    // The camera glides slowly; each depth slides by its own amount.
    const camX = t * 7 + 40 * noise1(t * .02 + s.seed), camY = t * 1.6 + 15 * noise1(t * .017 + s.seed + 9);

    // Faint stars, far behind everything.
    for (const st of s.stars) {
      const x = ((st.x - camX * DEPTH.stars) % w + w) % w, y = ((st.y - camY * DEPTH.stars) % h + h) % h;
      const edge = smooth(0, 12, x) * smooth(w, w - 12, x) * smooth(0, 12, y) * smooth(h, h - 12, y);
      const tw = .6 + .4 * noise1(t * .8 + st.seed);
      stamp(ctx, spark(st.tint, 32), x, y, st.size * 2.6, st.light * tw * edge * .8);
    }

    const one = new Float32Array(2);
    const fk = 1 / (DEPTH.far * 3.4) * .5, gk = 1 / 2.2, dk = 1 / 1.7;
    // The churn: the gas is pushed about by slow swirls, and regions of it
    // brighten and dim, worked out coarse.
    const gw = WARP_W + 1, cellX = w / WARP_W, cellY = h / WARP_H;
    for (let j = 0; j <= WARP_H; j++) for (let i = 0; i <= WARP_W; i++) {
      const X = (i * cellX + camX) / 260, Y = (j * cellY + camY) / 260, k = j * gw + i;
      s.wx[k] = 16 * noise3(X, Y, t * .05 + s.seed);
      s.wy[k] = 16 * noise3(X + 31, Y + 17, t * .05 + s.seed);
      s.glowing[k] = .7 + .5 * noise3(X * 1.3 + 50, Y * 1.3, t * .07 + s.seed);
      // Far haze: violet one way, deep blue the other.
      read(tl.far, 2, (i * cellX + camX * DEPTH.far) * fk, (j * cellY + camY * DEPTH.far) * fk, one);
      const haze = one[0]! * one[0]! * .2, hue = one[1]!;
      s.hr[k] = haze * (.34 - .28 * hue); s.hg[k] = haze * (.08 + .1 * hue); s.hb[k] = haze * (.6 + .15 * hue);
    }

    clear(f);
    const { gas, dust: dusty } = tl;
    for (let y = 0; y < bh; y++) {
      const Y = (y + .5) * sy, gy = Y / cellY, j0 = Math.min(WARP_H - 1, gy | 0), ly = gy - j0, fy = ly * ly * (3 - 2 * ly);
      for (let x = 0; x < bw; x++) {
        const X = (x + .5) * sx, gx = X / cellX, i0 = Math.min(WARP_W - 1, gx | 0), lx = gx - i0, fx = lx * lx * (3 - 2 * lx);
        // Churn at this spot.
        const k = j0 * gw + i0, ga = (1 - fx) * (1 - fy), gb = fx * (1 - fy), gc = (1 - fx) * fy, gd = fx * fy;
        const wx = s.wx[k]! * ga + s.wx[k + 1]! * gb + s.wx[k + gw]! * gc + s.wx[k + gw + 1]! * gd;
        const wy = s.wy[k]! * ga + s.wy[k + 1]! * gb + s.wy[k + gw]! * gc + s.wy[k + gw + 1]! * gd;
        const glowing = s.glowing[k]! * ga + s.glowing[k + 1]! * gb + s.glowing[k + gw]! * gc + s.glowing[k + gw + 1]! * gd;
        let r = s.hr[k]! * ga + s.hr[k + 1]! * gb + s.hr[k + gw]! * gc + s.hr[k + gw + 1]! * gd;
        let g = s.hg[k]! * ga + s.hg[k + 1]! * gb + s.hg[k + gw]! * gc + s.hg[k + gw + 1]! * gd;
        let b = s.hb[k]! * ga + s.hb[k + 1]! * gb + s.hb[k + gw]! * gc + s.hb[k + gw + 1]! * gd;
        // The bright gas, pushed by the churn (a wrapping tile, read smoothly).
        let u = (X + wx + camX) * gk, v = (Y + wy + camY) * gk;
        let x0 = Math.floor(u), y0 = Math.floor(v), ux = u - x0, vy = v - y0;
        let ra = (y0 & MASK) * T, rb = ((y0 + 1) & MASK) * T, ca = x0 & MASK, cb = (x0 + 1) & MASK;
        let p0 = (ra + ca) * 3, p1 = (ra + cb) * 3, p2 = (rb + ca) * 3, p3 = (rb + cb) * 3;
        let top = gas[p0]! + (gas[p1]! - gas[p0]!) * ux, bottom = gas[p2]! + (gas[p3]! - gas[p2]!) * ux;
        const dens = top + (bottom - top) * vy;
        top = gas[p0 + 1]! + (gas[p1 + 1]! - gas[p0 + 1]!) * ux; bottom = gas[p2 + 1]! + (gas[p3 + 1]! - gas[p2 + 1]!) * ux;
        const hue = top + (bottom - top) * vy;
        top = gas[p0 + 2]! + (gas[p1 + 2]! - gas[p0 + 2]!) * ux; bottom = gas[p2 + 2]! + (gas[p3 + 2]! - gas[p2 + 2]!) * ux;
        const lit = top + (bottom - top) * vy;
        // Dust in front, swept along a little more by the churn.
        u = (X + wx * .5 + camX * DEPTH.dust) * dk; v = (Y + wy * .5 + camY * DEPTH.dust) * dk;
        x0 = Math.floor(u); y0 = Math.floor(v); ux = u - x0; vy = v - y0;
        ra = (y0 & MASK) * T; rb = ((y0 + 1) & MASK) * T; ca = x0 & MASK; cb = (x0 + 1) & MASK;
        top = dusty[ra + ca]! + (dusty[ra + cb]! - dusty[ra + ca]!) * ux; bottom = dusty[rb + ca]! + (dusty[rb + cb]! - dusty[rb + ca]!) * ux;
        const dust = top + (bottom - top) * vy;
        const shade = ((Math.min(HUES - 1, hue * (HUES - 1) + .5 | 0)) * SHADES + Math.min(SHADES - 1, dens * glowing * (SHADES - 1) | 0)) * 3;
        const light = 1.5 * (1 - .9 * dust), clear = 1 - .6 * dust;
        r = (r + light * PALETTE[shade]!) * clear;
        g = (g + light * PALETTE[shade + 1]!) * clear;
        b = (b + light * PALETTE[shade + 2]!) * clear;
        // Light catching the edges of the dust: a gold rim.
        const rim = dust * (1 - dust) * dens * dens * .35, edge = lit * glowing * .5 * clear;
        const o = (y * bw + x) * 3;
        rgb[o] = r + rim + edge; rgb[o + 1] = g + rim * .55 + edge * .62; rgb[o + 2] = b + rim * .2 + edge * .7;
      }
    }
    present(ctx, f, box, { exposure: 3, gamma: 1.8, toe: .03, mask: s.mask, bloom: [.4, .35] });

    // A few bright stars in front, with lens spikes, twinkling slowly.
    ctx.globalCompositeOperation = 'lighter';
    for (const st of s.bright) {
      const x = ((st.x - camX * .6) % w + w) % w, y = st.y;
      const edge = smooth(0, 30, x) * smooth(w, w - 30, x);
      const tw = .75 + .25 * noise1(t * .5 + st.seed);
      stamp(ctx, flare(st.tint, 4), x, y, st.size * (.9 + .15 * tw), st.light * tw * edge);
      stamp(ctx, spark('#ffffff', 32), x, y, st.size * .22, st.light * edge);
    }
    ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1;
  },
};
export default nebula;
