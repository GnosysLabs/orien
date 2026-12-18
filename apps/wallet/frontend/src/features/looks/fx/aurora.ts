// Aurora: northern lights over a starry sky. Each curtain is a long ribbon of
// light hanging in the sky. Its lower edge snakes and folds back on itself in
// S-curves, and where a fold turns edge-on to us the curtain is bunched up, so
// it looks brighter there, just as it does in the real sky. Fine rays rise
// from the edge, drifting sideways and flickering, leaning a little, green at
// the bright lower edge (with a pink fringe just beneath), through teal into
// violet at the top. Built up as light in a small buffer, tone mapped, and
// given a soft bloom.
import { stamp, type Fx } from './engine.ts';
import { clamp, count, noise1, noise2, smooth, spark, TAU } from './kit.ts';
import { clear, field, present, type Field } from './_light.ts';

// Colour and brightness up a ray, from just under its lower edge (negative)
// to its top (1): [height, brightness, red, green, blue], in linear light.
type Stop = [number, number, number, number, number];
const GREEN: Stop[] = [
  [-.08, 0, 1, .05, .45], [-.04, .2, 1, .06, .5], [-.012, .32, .9, .22, .5], [.014, 3, .25, 1, .4], [.05, 2.2, .12, 1, .3],
  [.085, .8, .05, 1, .26], [.2, .42, .03, .9, .36], [.36, .22, .03, .7, .55], [.5, .13, .08, .42, .8], [.64, .09, .3, .16, .95],
  [.78, .065, .7, .08, .85], [.9, .035, .9, .06, .55], [1, 0, .9, .05, .45],
];
const TEAL: Stop[] = [
  [-.06, 0, .9, .1, .6], [-.025, .08, .9, .15, .65], [.008, 1.5, .2, 1, .75], [.06, .85, .04, .95, .55],
  [.16, .42, .03, .82, .65], [.38, .18, .05, .5, .9], [.6, .09, .35, .15, 1], [.8, .05, .75, .08, .8], [1, 0, .8, .05, .5],
];
const VIOLET: Stop[] = [
  [-.05, 0, .9, .1, .7], [.008, 1, .4, .5, 1], [.07, .55, .25, .35, 1], [.25, .25, .4, .14, .95], [.55, .1, .75, .1, .8], [1, 0, .8, .05, .5],
];
const ROWS = 160, BELOW = .1;

/** The colour of a ray at each of ROWS heights, from BELOW under the edge to its top. */
function profile(stops: Stop[]) {
  const lut = new Float32Array(ROWS * 3);
  for (let i = 0; i < ROWS; i++) {
    const k = -BELOW + (1 + BELOW) * i / (ROWS - 1);
    let j = 0;
    while (j < stops.length - 2 && stops[j + 1]![0] < k) j++;
    const a = stops[j]!, b = stops[j + 1]!, u = smooth(a[0], b[0], k);
    const light = a[1] + (b[1] - a[1]) * u;
    for (let c = 0; c < 3; c++) lut[i * 3 + c] = light * (a[c + 2]! + (b[c + 2]! - a[c + 2]!) * u);
  }
  return lut;
}

// A long run of smooth random values, for the fine rays along a curtain.
const RAYS = new Float32Array(4096);
{
  let a = 7;
  for (let i = 0; i < 4096; i++) { a = (a * 1103515245 + 12345) & 0x7fffffff; RAYS[i] = (a / 0x7fffffff) ** 2; }
}
function rays(x: number) {
  const i = Math.floor(x), f = x - i, u = f * f * (3 - 2 * f);
  return RAYS[i & 4095]! + (RAYS[(i + 1) & 4095]! - RAYS[i & 4095]!) * u;
}

type Curtain = {
  seed: number; lut: Float32Array;
  /** Lower edge (fraction of the height), how much it undulates, ray height. */
  base: number; rise: number; tall: number;
  /** Brightness, fold length (in box spans) and strength (near 1 it turns edge-on), drift speed. */
  light: number; wave: number; fold: number; speed: number;
  /** How far the near and far parts of a fold sit apart on screen (fraction of the height). */
  depth: number;
};
type Star = { x: number; y: number; size: number; light: number; seed: number };
type State = {
  f: Field; mask: Float32Array; curtains: Curtain[]; stars: Star[];
  // Per frame, at knots along each curtain: where the edge is, how tall and bright.
  kx: Float32Array; ky: Float32Array; kh: Float32Array; kl: Float32Array;
};

const KNOT = 6; // CSS px between knots along a curtain

const aurora: Fx<State> = {
  warm: 8,
  fps: 30,
  setup(box, rand) {
    const { w, h } = box;
    // Rays stand upright, so the light needs less detail down than across.
    const f = field(box, clamp(w / 380, 1.4, 2), clamp(h / 100, 1.6, 2.4));
    // Keep the brightest light a little off the avatar and name (middle left),
    // and let the light thin out at the far left and right.
    const mask = new Float32Array(f.bw * f.bh);
    for (let y = 0; y < f.bh; y++) for (let x = 0; x < f.bw; x++) {
      const cx = (x + .5) * f.sx, cy = (y + .5) * f.sy;
      const dx = (cx - Math.min(w * .22, 190)) / Math.min(w * .3, 230), dy = (cy - h * .55) / (h * .32);
      mask[y * f.bw + x] = (1 - .5 * Math.exp(-(dx * dx + dy * dy))) * (.7 + .3 * smooth(0, w * .15, cx) * smooth(w, w * .85, cx));
    }
    const curtains: Curtain[] = [
      // Far and high: violet, faint.
      { seed: rand() * 50, lut: profile(VIOLET), base: .4, rise: .08, tall: .4, light: .22, wave: 1.3, fold: .7, speed: .7, depth: .05 },
      // Middle: teal, soft.
      { seed: rand() * 50, lut: profile(TEAL), base: .5, rise: .1, tall: .5, light: .34, wave: 1.7, fold: .8, speed: .85, depth: .07 },
      // Close: the bright green curtain.
      { seed: rand() * 50, lut: profile(GREEN), base: .6, rise: .13, tall: .62, light: 1.1, wave: 2.3, fold: .95, speed: 1, depth: .1 },
    ];
    const stars = Array.from({ length: count(box, 5, 10, 80) }, () => ({
      x: rand() * w, y: Math.pow(rand(), 1.4) * h * .85, size: .8 + Math.pow(rand(), 5) * 3.2, light: .3 + rand() * .7, seed: rand() * 100,
    }));
    const n = Math.ceil((w + h * 2) / KNOT) + 4;
    return { f, mask, curtains, stars, kx: new Float32Array(n), ky: new Float32Array(n), kh: new Float32Array(n), kl: new Float32Array(n) };
  },
  draw(ctx, s, box, t) {
    const { w, h } = box, f = s.f, { bw, bh, sx, sy, rgb } = f;

    // A deep night-blue sky behind it all, darkest at the top.
    const sky = ctx.createLinearGradient(0, 0, 0, h);
    sky.addColorStop(0, 'rgba(4,10,30,.55)'); sky.addColorStop(.45, 'rgba(5,14,32,.33)'); sky.addColorStop(.85, 'rgba(6,16,30,0)');
    ctx.fillStyle = sky; ctx.fillRect(0, 0, w, h);
    // Stars: faint, twinkling slowly, fewer near the horizon.
    for (const star of s.stars) {
      const tw = .55 + .45 * noise1(t * .6 + star.seed);
      const a = star.light * tw * (1 - star.y / h * .7);
      stamp(ctx, spark(star.size > 2 ? '#cfe3ff' : '#b8c8ff', 32), star.x, star.y, star.size * 3.4, a);
    }

    clear(f);
    for (const c of s.curtains) {
      // Knots along the curtain, through its own length `u` (CSS px). It folds
      // through depth: `z` is -1 near, 1 far. Near parts stand higher, taller and brighter.
      const span = Math.max(h, w / 3.2), len = span * c.wave, k = TAU / len, tt = t * c.speed;
      const n = s.kx.length, u0 = -h;
      for (let i = 0; i < n; i++) {
        const u = u0 + i * KNOT;
        // The curtain meanders like a river seen from above: it runs along,
        // turns back on itself through depth, then on again (an S), so the
        // lower edge snakes and the folds face us edge-on.
        const phase = u * k + 3 * noise2(u / (len * 2.6) + c.seed, tt * .05) - tt * .2;
        const back = c.fold / (2 * k) * smooth(-.7, .7, noise2(u / (len * 1.9) + c.seed + 9, tt * .04));
        const z = Math.sin(phase), near = 1 / (1 + .28 * z);
        s.kx[i] = u - back * Math.sin(2 * phase);
        s.ky[i] = h * (c.base + c.rise * noise2(u / (span * 4.5) + c.seed + 3, tt * .03) + z * c.depth + .018 * noise2(u / (span * .4) + c.seed, tt * .12));
        s.kh[i] = h * c.tall * near * (.72 + .28 * noise2(u / (span * .9) + c.seed + 5, tt * .07));
        // Slow surges of brightness run along the curtain.
        s.kl[i] = c.light * near * near * (.06 + .94 * smooth(-.25, .65, noise2(u / (span * 1.8) - tt * .11, c.seed + 7)));
      }
      // Rays: strips spaced closely enough on screen that they merge into a sheet.
      const lut = c.lut, scale = (ROWS - 1) / (1 + BELOW);
      const lean = .1 + .06 * noise1(tt * .05 + c.seed);
      for (let i = 0; i < n - 1; i++) {
        const x0 = s.kx[i]!, x1 = s.kx[i + 1]!, y0 = s.ky[i]!, y1 = s.ky[i + 1]!;
        if (Math.max(x0, x1) < -h * .5 || Math.min(x0, x1) > w + 2) continue;
        const steps = Math.ceil(Math.max(Math.abs(x1 - x0) / (sx * .7), Math.abs(y1 - y0) / (sy * .5), 1));
        const ds = KNOT / steps;
        for (let j = 0; j < steps; j++) {
          const q = j / steps, u = u0 + (i + q) * KNOT;
          const x = x0 + (x1 - x0) * q, y = y0 + (y1 - y0) * q;
          // Fine rays drift along the curtain and flicker.
          const fine = rays(u * .085 + tt * 1.1 + c.seed * 40) * .65 + rays(u * .21 - tt * 1.7 + c.seed * 70) * .55;
          const light = (s.kl[i]! + (s.kl[i + 1]! - s.kl[i]!) * q) * (.12 + fine * fine * 1.6) * ds / sx;
          if (light < .002) continue;
          const tall = (s.kh[i]! + (s.kh[i + 1]! - s.kh[i]!) * q) * (.62 + .5 * rays(u * .05 + c.seed * 90));
          // Lay the ray into the buffer, row by row from its top to just under its edge.
          const base = y / sy, rows = tall / sy, top = Math.max(0, Math.ceil(base - rows)), bottom = Math.min(bh - 1, Math.floor(base + rows * BELOW));
          const slope = lean * sy / sx, dl = scale / rows;
          let px = x / sx - .5 + (base - top) * slope, lf = ((base - top) / rows + BELOW) * scale;
          for (let row = top; row <= bottom; row++, px -= slope, lf -= dl) {
            if (lf >= ROWS || px < 0) continue;
            if (lf < 0) break;
            const col = px | 0;
            if (col >= bw - 1) continue;
            const wr = (px - col) * light, wl = light - wr, o = (row * bw + col) * 3, l = (lf | 0) * 3;
            const r = lut[l]!, g = lut[l + 1]!, b = lut[l + 2]!;
            rgb[o] = rgb[o]! + r * wl; rgb[o + 1] = rgb[o + 1]! + g * wl; rgb[o + 2] = rgb[o + 2]! + b * wl;
            rgb[o + 3] = rgb[o + 3]! + r * wr; rgb[o + 4] = rgb[o + 4]! + g * wr; rgb[o + 5] = rgb[o + 5]! + b * wr;
          }
        }
      }
    }
    present(ctx, f, box, { exposure: 2.8, gamma: 1.6, mask: s.mask, bloom: [.45, .4] });
  },
};
export default aurora;
