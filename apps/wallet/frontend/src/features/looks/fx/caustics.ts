// Lagoon: dancing light on the floor of a sunlit pool. The bright web of
// lines is real caustics: light bent by a rippling water surface, worked out
// once by tracing rays through it into a tile that wraps. Two layers of it
// slide past each other at different sizes, angles and speeds, and only
// where both are bright does light show, so the web keeps knotting, breaking
// and re-forming instead of just sliding. Aqua, white-hot where lines cross,
// with a soft glow; tiny bubbles rise through it and catch the light.
import { seeded, sprite, stamp, type Fx } from './engine.ts';
import { clamp, count, glow, hump, noise1, TAU } from './kit.ts';

const T = 384; // the tile, in texels

// --- The caustics tile ----------------------------------------------------------
// Kept as plain numbers (a web engine can't drop those), and copied into a
// canvas for drawing. Aqua, with the light in the alpha.
let tile: ImageData | null = null;
function caustics(): ImageData {
  if (tile) return tile;
  const rand = seeded(0x1a6007);
  // The water surface: waves whose crests wrap around the tile exactly.
  const waves: { kx: number; ky: number; a: number; ph: number }[] = [];
  // A few long swells and more, smaller ripples, as on real water.
  const bands = [[2, 3.6, 3], [3.6, 6, 4], [6, 10, 5]] as const;
  for (const [lo, hi, many] of bands) {
    for (let found = 0; found < many;) {
      const n = Math.round(rand() * hi * 2 - hi), m = Math.round(rand() * hi * 2 - hi), k = Math.hypot(n, m);
      if (k < lo || k > hi) continue;
      const kx = TAU * n / T, ky = TAU * m / T;
      waves.push({ kx, ky, a: (.5 + .5 * rand()) * .8 / (kx * kx + ky * ky), ph: rand() * TAU });
      found++;
    }
  }
  // The surface's slope at each texel corner. It changes slowly, so in
  // between it's read off these by blending neighbours.
  const D = .36, gx = new Float32Array(T * T), gy = new Float32Array(T * T), light = new Float32Array(T * T);
  const sA = new Float32Array(T), cA = new Float32Array(T), sB = new Float32Array(T), cB = new Float32Array(T);
  for (const w of waves) {
    for (let i = 0; i < T; i++) {
      sA[i] = Math.sin(w.kx * i); cA[i] = Math.cos(w.kx * i);
      sB[i] = Math.sin(w.ky * i + w.ph); cB[i] = Math.cos(w.ky * i + w.ph);
    }
    const ax = -w.a * w.kx * D, ay = -w.a * w.ky * D;
    for (let j = 0; j < T; j++) {
      const sb = sB[j]!, cb = cB[j]!, row = j * T;
      for (let i = 0; i < T; i++) {
        const s = sA[i]! * cb + cA[i]! * sb; // sin(kx x + ky y + ph)
        gx[row + i] = gx[row + i]! + ax * s; gy[row + i] = gy[row + i]! + ay * s;
      }
    }
  }
  // Rays fall straight down, two per texel each way, and the surface bends
  // them: each lands D times the slope away from where it came in. Where
  // many land close together the light is bright: that's the web.
  for (let j = 0; j < T; j++) {
    const j1 = j + 1 === T ? 0 : j + 1;
    for (let i = 0; i < T; i++) {
      const i1 = i + 1 === T ? 0 : i + 1;
      const a = j * T + i, b = j * T + i1, c = j1 * T + i, d = j1 * T + i1;
      for (let k = 0; k < 4; k++) {
        const u = k & 1 ? .75 : .25, v = k & 2 ? .75 : .25;
        const ga = (1 - u) * (1 - v), gb = u * (1 - v), gc = (1 - u) * v, gd = u * v;
        let x = i + u + ga * gx[a]! + gb * gx[b]! + gc * gx[c]! + gd * gx[d]! - .5;
        let y = j + v + ga * gy[a]! + gb * gy[b]! + gc * gy[c]! + gd * gy[d]! - .5;
        if (x < 0) x += T; else if (x >= T) x -= T;
        if (y < 0) y += T; else if (y >= T) y -= T;
        const x0 = x | 0, y0 = y | 0, fx = x - x0, fy = y - y0;
        const x1 = x0 + 1 === T ? 0 : x0 + 1, r0 = y0 * T, r1 = (y0 + 1 === T ? 0 : y0 + 1) * T;
        light[r0 + x0] = light[r0 + x0]! + (1 - fx) * (1 - fy) * .25; light[r0 + x1] = light[r0 + x1]! + fx * (1 - fy) * .25;
        light[r1 + x0] = light[r1 + x0]! + (1 - fx) * fy * .25; light[r1 + x1] = light[r1 + x1]! + fx * fy * .25;
      }
    }
  }
  // A light blur (wrapping round) to settle the last grain, then light to
  // alpha, squashed a little so lines many times brighter than the floor still have room.
  tile = new ImageData(T, T);
  for (let y = 0; y < T; y++) for (let x = 0; x < T; x++) {
    const l = x ? x - 1 : T - 1, r = x + 1 === T ? 0 : x + 1, c = y * T;
    const u = (y ? y - 1 : T - 1) * T, d = (y + 1 === T ? 0 : y + 1) * T, p = c + x;
    const v = (light[p]! * 4 + (light[c + l]! + light[c + r]! + light[u + x]! + light[d + x]!) * 2
      + light[u + l]! + light[u + r]! + light[d + l]! + light[d + r]!) / 16;
    tile.data[p * 4] = 79; tile.data[p * 4 + 1] = 230; tile.data[p * 4 + 2] = 212;
    tile.data[p * 4 + 3] = 255 * Math.pow(clamp(v / 3), .8);
  }
  return tile;
}

/** A small rising bubble: a thin bright rim and a glint near the top. */
const bubble = () => sprite('lagoon-bubble', 48, 48, (ctx, w) => {
  const r = w / 2, g = ctx.createRadialGradient(r, r, 0, r, r, r);
  g.addColorStop(0, 'rgba(160,255,240,.05)'); g.addColorStop(.62, 'rgba(160,255,240,.1)');
  g.addColorStop(.82, 'rgba(200,255,250,.65)'); g.addColorStop(.92, 'rgba(220,255,255,.3)'); g.addColorStop(1, 'rgba(200,255,250,0)');
  ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
  const s = ctx.createRadialGradient(r * .68, r * .62, 0, r * .68, r * .62, r * .3);
  s.addColorStop(0, 'rgba(255,255,255,.95)'); s.addColorStop(1, 'rgba(255,255,255,0)');
  ctx.fillStyle = s; ctx.fillRect(0, 0, w, w);
});

type Layer = { scale: number; turn: number; vx: number; vy: number; x: number; y: number };
type Bubble = { x: number; y: number; size: number; speed: number; seed: number; life: number; span: number };
type State = {
  rand: () => number; q: number;
  /** The tile as a canvas, and a fill made from it; remade now and then in case the engine drops them. */
  tex: HTMLCanvasElement; fill: CanvasPattern | null; made: number;
  /** Where the two layers meet, the finished light, and small copies for the glow. */
  mix: HTMLCanvasElement; out: HTMLCanvasElement; halves: HTMLCanvasElement[];
  layers: Layer[]; bubbles: Bubble[];
};

function refill(s: State, t: number) {
  const ctx = s.tex.getContext('2d');
  if (ctx) { ctx.putImageData(caustics(), 0, 0); s.fill = ctx.createPattern(s.tex, 'repeat'); }
  s.made = t;
}

function launch(b: Bubble, box: { w: number; h: number }, rand: () => number, fresh: boolean) {
  b.x = rand() * box.w; b.size = 3 + Math.pow(rand(), 2) * 6;
  b.speed = (10 + b.size * 4) * (.8 + rand() * .4);
  b.span = (box.h * (.5 + rand() * .6)) / b.speed;
  b.life = fresh ? rand() : 0;
  b.y = box.h + 4 - (fresh ? b.life * b.span * b.speed : 0);
  b.seed = rand() * 100;
}

const lagoon: Fx<State> = {
  warm: 6,
  fps: 30,
  setup(box, rand) {
    const { w, h } = box;
    const make = (cw: number, ch: number) => { const c = document.createElement('canvas'); c.width = Math.max(2, Math.ceil(cw)); c.height = Math.max(2, Math.ceil(ch)); return c; };
    // The light is soft, so it's put together a little under CSS size (a bit finer on sharp screens).
    const q = box.dpr > 1.2 ? .85 : .62;
    const tex = make(T, T);
    // Sizes: CSS px per texel, so the web's cells are about the same size in any box.
    const unit = clamp(h / 170, .8, 1.5);
    const layers: Layer[] = [
      { scale: 1.2 * unit, turn: .35, vx: 9, vy: -4, x: rand() * T, y: rand() * T },
      { scale: .95 * unit, turn: -.85, vx: -7, vy: 5, x: rand() * T, y: rand() * T },
    ];
    const bubbles = Array.from({ length: count(box, 1.1, 4, 26) }, () => {
      const b: Bubble = { x: 0, y: 0, size: 0, speed: 0, seed: 0, life: 0, span: 1 };
      launch(b, box, rand, true);
      return b;
    });
    const s: State = {
      rand, q, tex, fill: null, made: 0,
      mix: make(w * q, h * q), out: make(w * q, h * q), halves: [2, 4, 8, 16].map(k => make(w * q / k, h * q / k)),
      layers, bubbles,
    };
    refill(s, 0);
    return s;
  },
  update(s, box, _t, dt) {
    for (const b of s.bubbles) {
      b.y -= b.speed * dt;
      b.life += dt / b.span;
      if (b.life >= 1) launch(b, box, s.rand, false);
    }
  },
  draw(ctx, s, box, t) {
    const { w, h } = box;
    if (t - s.made > 6 || t < s.made) refill(s, t);
    const m = s.mix.getContext('2d');
    if (!m || !s.fill) return;
    const mw = s.mix.width, mh = s.mix.height;
    m.setTransform(1, 0, 0, 1, 0, 0);
    m.globalCompositeOperation = 'source-over'; m.globalAlpha = 1;
    m.clearRect(0, 0, mw, mh);
    // Each layer drifts on a slow, wandering current.
    for (let i = 0; i < s.layers.length; i++) {
      const L = s.layers[i]!;
      const sway = 18 * noise1(t * .05 + i * 7);
      const k = L.scale * s.q, c = Math.cos(L.turn) * k, n = Math.sin(L.turn) * k;
      const ox = L.x + L.vx * t + sway, oy = L.y + L.vy * t - sway * .6;
      s.fill.setTransform(new DOMMatrix([c, n, -n, c, -(ox * c - oy * n), -(ox * n + oy * c)]));
      m.globalCompositeOperation = i ? 'destination-in' : 'source-over';
      m.fillStyle = s.fill;
      m.fillRect(0, 0, mw, mh);
      if (i) continue;
      // The light is strongest up top, as if thrown up from the water, and
      // keeps softer behind the avatar and name.
      m.setTransform(1, 0, 0, 1, 0, 0);
      m.globalCompositeOperation = 'destination-in';
      const fade = m.createLinearGradient(0, mh * .3, 0, mh);
      fade.addColorStop(0, '#000'); fade.addColorStop(1, 'rgba(0,0,0,.3)');
      m.fillStyle = fade; m.fillRect(0, 0, mw, mh);
      m.globalCompositeOperation = 'destination-out';
      m.translate(Math.min(w * .2, 170) * s.q, h * .52 * s.q); m.scale(1, .55);
      stamp(m, glow('#000', .2), 0, 0, Math.min(w * .75, 520) * s.q, .45);
      m.setTransform(1, 0, 0, 1, 0, 0); m.globalAlpha = 1;
    }
    // Everything is put together at this size, then laid over the box once.
    // The hottest light: the web times itself, so only the strongest lines and
    // the knots where they cross stay; doubled, it burns through to white.
    const out = s.out.getContext('2d');
    if (!out) return;
    out.globalCompositeOperation = 'source-over'; out.globalAlpha = 1;
    out.clearRect(0, 0, mw, mh);
    out.drawImage(s.mix, 0, 0);
    out.globalCompositeOperation = 'destination-in';
    out.drawImage(s.mix, 0, 0);
    // The light breathes a little, as the sun comes and goes.
    const breathe = .85 + .15 * noise1(t * .23 + 5);
    out.globalCompositeOperation = 'lighter';
    out.globalAlpha = breathe;
    out.drawImage(s.out, 0, 0);
    out.drawImage(s.out, 0, 0);
    out.globalAlpha = .45 * breathe;
    out.drawImage(s.mix, 0, 0);
    // Glow: the light halved again and again (each halving is a fair blur),
    // and the smaller copies laid back over, wide and soft.
    let from = s.mix;
    for (let i = 0; i < s.halves.length; i++) {
      const to = s.halves[i]!, hc = to.getContext('2d');
      if (!hc) break;
      hc.clearRect(0, 0, to.width, to.height);
      hc.drawImage(from, 0, 0, to.width, to.height);
      from = to;
      if (i >= 2) { out.globalAlpha = i === 2 ? .5 : .45; out.drawImage(to, 0, 0, mw, mh); }
    }
    ctx.save();
    ctx.imageSmoothingEnabled = true; ctx.imageSmoothingQuality = 'low';
    ctx.drawImage(s.out, 0, 0, w, h);
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'lighter';
    // Bubbles, wobbling as they rise.
    for (const bb of s.bubbles) {
      const x = bb.x + Math.sin(t * (1.4 + bb.size * .1) + bb.seed) * (1.5 + bb.size * .3);
      stamp(ctx, bubble(), x, bb.y, bb.size * 2, hump(bb.life) * .8);
    }
    ctx.restore();
  },
};
export default lagoon;
