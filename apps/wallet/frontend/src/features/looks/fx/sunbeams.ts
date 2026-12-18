// Sunbeams: warm shafts of light slanting down through soft haze from a sun
// just past the top right corner, as if through leaves or broken cloud. The
// shafts slowly breathe, widening, narrowing and drifting as the leaves move;
// the haze they light up drifts too. Specks of dust float in the air and only
// glint when they pass through a beam. A gentle lens bloom sits at the sun.
import { sprite, stamp, type Fx } from './engine.ts';
import { clamp, count, flare, glow, hump, noise1, noise2, smooth, spark } from './kit.ts';
import { clear, field, present, type Field } from './_light.ts';

const BINS = 1024; // directions the light is worked out for each frame
const HAZE_W = 28, HAZE_H = 10; // the drifting haze, worked out coarse and smoothed

type Mote = { x: number; y: number; depth: number; life: number; span: number; seed: number };
type State = {
  f: Field; rand: () => number;
  /** The sun, and the spread of directions from it that cross the box. */
  sun: { x: number; y: number }; glowAt: { x: number; y: number }; a0: number; a1: number;
  /** Per buffer pixel: which direction it lies in, and the beam and haze glow colour there. */
  dir: Uint16Array; beam: Float32Array; ambient: Float32Array;
  /** Per frame: brightness of the light in each direction, and the haze. */
  shafts: Float32Array; haze: Float32Array;
  motes: Mote[];
};

/** An out-of-focus speck: a soft disc with a slightly brighter rim, like a lens draws it. */
const bokeh = () => sprite('sunbeams-bokeh', 64, 64, (ctx, w) => {
  const r = w / 2, g = ctx.createRadialGradient(r, r, 0, r, r, r);
  g.addColorStop(0, 'rgba(255,226,170,.55)'); g.addColorStop(.72, 'rgba(255,220,160,.7)');
  g.addColorStop(.86, 'rgba(255,214,150,.9)'); g.addColorStop(.95, 'rgba(255,206,140,.3)'); g.addColorStop(1, 'rgba(255,200,130,0)');
  ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
});

/** How far a beam of light reaches before it has faded, in CSS px. */
const reach = (w: number, h: number) => Math.hypot(w, h) * 1.05;

function spawn(m: Mote, box: { w: number; h: number }, rand: () => number, fresh: boolean) {
  m.x = rand() * box.w; m.y = rand() * box.h;
  m.life = fresh ? rand() : 0;
  m.span = 9 + rand() * 9;
  m.seed = rand() * 100;
}

const sunbeams: Fx<State> = {
  warm: 5,
  fps: 30,
  setup(box, rand) {
    const { w, h } = box;
    const f = field(box, clamp(w / 250, 2.2, 3.2));
    // Shafts point back to a sun high above the top right corner, so they
    // only fan out a little; the light pours in at the corner.
    const sun = { x: w * .96, y: -Math.max(h * 1.1, w * .35) }, glowAt = { x: w * .88, y: -h * .12 };
    // Directions (angles down from the sun) that reach any part of the box.
    const corners = [[0, 0], [w, 0], [0, h], [w, h]].map(([x, y]) => Math.atan2(y! - sun.y, x! - sun.x));
    const a0 = Math.min(...corners) - .05, a1 = Math.max(...corners) + .05;
    const n = f.bw * f.bh, dir = new Uint16Array(n), beam = new Float32Array(n * 3), ambient = new Float32Array(n * 3);
    const far = reach(w, h);
    for (let y = 0; y < f.bh; y++) for (let x = 0; x < f.bw; x++) {
      const px = (x + .5) * f.sx, py = (y + .5) * f.sy, p = y * f.bw + x;
      dir[p] = clamp((Math.atan2(py - sun.y, px - sun.x) - a0) / (a1 - a0)) * (BINS - 1);
      // Beams are brightest and whitest where the light comes in, warmer and
      // fainter further down, and gone before the far corner.
      const r = Math.hypot(px - glowAt.x, (py - glowAt.y) * 1.3) / (far * 1.05);
      const fall = Math.pow(1 - smooth(0, 1.15, r), 1.6) / (1 + r * 2.6);
      const warm = smooth(0, .7, r);
      beam[p * 3] = fall; beam[p * 3 + 1] = fall * (.8 - .2 * warm); beam[p * 3 + 2] = fall * (.52 - .22 * warm);
      // The air around the light glows a little on its own.
      const near = 1 / (1 + (r * 9) ** 2);
      ambient[p * 3] = near * .3; ambient[p * 3 + 1] = near * .22; ambient[p * 3 + 2] = near * .12;
    }
    const many = count(box, 4, 12, 100);
    const motes = Array.from({ length: many }, (_, i) => {
      const m: Mote = { x: 0, y: 0, depth: i / many, life: 0, span: 1, seed: 0 };
      spawn(m, box, rand, true);
      return m;
    });
    return {
      f, rand, sun, glowAt, a0, a1, dir, beam, ambient, motes,
      shafts: new Float32Array(BINS), haze: new Float32Array(HAZE_W * HAZE_H),
    };
  },
  update(s, box, t, dt) {
    // Dust drifts on slow eddies, sinking a touch; each speck fades in and out over its life.
    for (const m of s.motes) {
      const speed = 4 + m.depth * 10;
      m.x += (noise2(m.x * .006 + m.seed, t * .07) * speed - speed * .25) * dt;
      m.y += (noise2(m.y * .006 + m.seed + 40, t * .07) * speed + speed * .12) * dt;
      m.life += dt / m.span;
      if (m.life >= 1 || m.x < -20 || m.x > box.w + 20 || m.y < -20 || m.y > box.h + 20) spawn(m, box, s.rand, false);
    }
  },
  draw(ctx, s, box, t) {
    const { w, h } = box, f = s.f, { bw, bh, rgb } = f;
    // The light in each direction: two layers of gaps in the leaves, moving at
    // different speeds, so shafts open, close and drift instead of strobing.
    const sh = s.shafts, span = s.a1 - s.a0;
    const breathe = .85 + .15 * noise1(t * .09 + 3);
    for (let i = 0; i < BINS; i++) {
      const a = (s.a0 + span * i / (BINS - 1)) * 1;
      const broad = smooth(0, .6, noise2(a * 16 + t * .018, t * .07));
      const fine = smooth(-.25, .65, noise2(a * 45 - t * .03, t * .13 + 20));
      const thin = smooth(.2, .8, noise2(a * 120 + t * .02, t * .2 + 50));
      sh[i] = breathe * (broad * (.3 + .7 * fine) + .2 * thin * fine);
    }
    // Haze: soft, slowly drifting patches of thicker air.
    const hz = s.haze;
    for (let y = 0; y < HAZE_H; y++) for (let x = 0; x < HAZE_W; x++) {
      hz[y * HAZE_W + x] = .3 + .7 * smooth(-.55, .55, noise2(x * .3 - t * .05, y * .45 + t * .02));
    }
    clear(f);
    const { dir, beam, ambient } = s, kx = (HAZE_W - 1) / bw, ky = (HAZE_H - 1) / bh;
    for (let y = 0; y < bh; y++) {
      const hy = y * ky, y0 = hy | 0, fy = hy - y0, row0 = y0 * HAZE_W, row1 = Math.min(HAZE_H - 1, y0 + 1) * HAZE_W;
      for (let x = 0; x < bw; x++) {
        const hx = x * kx, x0 = hx | 0, fx = hx - x0, x1 = Math.min(HAZE_W - 1, x0 + 1);
        const top = hz[row0 + x0]! + (hz[row0 + x1]! - hz[row0 + x0]!) * fx;
        const bottom = hz[row1 + x0]! + (hz[row1 + x1]! - hz[row1 + x0]!) * fx;
        const haze = top + (bottom - top) * fy;
        const p = y * bw + x, i = p * 3, light = sh[dir[p]!]! * haze;
        rgb[i] = beam[i]! * light + ambient[i]! * haze;
        rgb[i + 1] = beam[i + 1]! * light + ambient[i + 1]! * haze;
        rgb[i + 2] = beam[i + 2]! * light + ambient[i + 2]! * haze;
      }
    }
    present(ctx, f, box, { exposure: 2.2, gamma: 1.7, toe: .08, bloom: [.22, .12] });

    // Dust: glints only where a beam passes through it.
    ctx.globalCompositeOperation = 'lighter';
    const far = reach(w, h);
    for (const m of s.motes) {
      const a = Math.atan2(m.y - s.sun.y, m.x - s.sun.x), r = Math.hypot(m.x - s.glowAt.x, (m.y - s.glowAt.y) * 1.3) / (far * 1.05);
      const k = clamp((a - s.a0) / span) * (BINS - 1);
      const lit = smooth(.08, .5, sh[k | 0]!) * (1 - smooth(.25, 1.1, r));
      // Flakes turn as they drift, so they flash now and then.
      const flash = .6 + .6 * Math.pow(.5 + .5 * noise1(t * 1.6 + m.seed), 3);
      const alpha = lit * flash * hump(m.life);
      if (alpha < .01) continue;
      if (m.depth > .86) {
        // Close and out of focus: a soft lens disc, lit up as it crosses a beam.
        stamp(ctx, bokeh(), m.x, m.y, 18 + (m.depth - .86) * 160, alpha * .5);
      } else {
        const size = 6 + m.depth * 8;
        stamp(ctx, spark('#ffdca0', 32), m.x, m.y, size, Math.min(1, alpha * (.9 + m.depth)));
        // The brightest catch a glint.
        if (alpha > .55) stamp(ctx, flare('#ffd890', 4), m.x, m.y, size * 3.2, (alpha - .55) * 1.6);
      }
    }

    // Lens bloom at the sun: a wide warm glow, a hot core and a faint streak.
    const sx = s.glowAt.x, sy = s.glowAt.y;
    stamp(ctx, glow('#ffa850', .05), sx, sy, h * 2.2, .2);
    stamp(ctx, glow('#fff1d6', .2), sx, sy + h * .05, h * .9, .55);
    ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1;
  },
};
export default sunbeams;
