// Gold dust: fine gold leaf swirling in a slow, heavy current, like dust in a
// sunbeam or a snow globe of gold. Hundreds of specks at different depths
// drift and curl through gentle eddies, gathering in soft flowing streams
// with a warm haze where they're thickest. Each one glints, a brief star of
// light, as it turns to face the light; a few close ones float by as soft
// out-of-focus discs.
import { sprite, type Fx } from './engine.ts';
import { clamp, count, lerp, noise3, smooth, TAU, type RGB } from './kit.ts';
import { bloom, curl, dab, dabOval, falloff, radial, scaleFor } from './_sparks.ts';

type Mote = {
  x: number; y: number; depth: number; tone: number; size: number;
  flake: boolean; angle: number; cut: number; // a flake of gold leaf: which way it's turned, and its shape
  spin: number; turn: number;   // how it tumbles: its angle and speed
  tilt: number; roll: number;   // a second, slower turn, so glints come irregularly
  seed: number;
};
type State = {
  motes: Mote[]; k: number; air: { x: number; y: number }; seed: number;
  ox: number; oy: number;       // how far the current has carried everything
  haze: HTMLCanvasElement; pixels: ImageData | null; cell: number;
};

// Champagne to deep gold.
const TONES: RGB[] = [[255, 236, 190], [255, 218, 128], [255, 196, 80], [240, 162, 50], [214, 128, 34]];
// A speck: a small solid point of gold with a little soft light around it.
const speck = (i: number) => radial('gold-speck:' + i, 32, r => {
  const c = TONES[i]!, hot = 1 - smooth(0, .3, r);
  return [lerp(c[0], 255, hot * .6), lerp(c[1], 250, hot * .6), lerp(c[2], 230, hot * .6), Math.max(1 - smooth(.18, .34, r), falloff(r, .3) * .5)];
});
const warm = () => radial('gold-warm', 96, r => [255, lerp(214, 160, r), lerp(130, 60, r), bloom(r)]);
// Close and out of focus: a soft round blur of golden light.
const bokeh = () => radial('gold-bokeh', 64, r => [255, lerp(228, 205, r), lerp(150, 100, r), 1 - smooth(.3, 1, r)]);
// A flake of gold leaf: a little uneven sheet, lit across one side. Three
// cuts, so they don't all look alike.
const CUTS = [
  [[.18, .3], [.62, .1], [.88, .5], [.5, .9], [.12, .68]],
  [[.1, .5], [.45, .16], [.92, .3], [.7, .8], [.3, .86]],
  [[.25, .14], [.8, .26], [.76, .74], [.2, .84]],
];
const flake = (i: number, cut: number) => sprite('gold-flake:' + i + ':' + cut, 24, 24, (ctx, w, h) => {
  const c = TONES[i]!, g = ctx.createLinearGradient(0, 0, w, h);
  g.addColorStop(0, `rgb(255,${Math.min(255, c[1] + 34)},${Math.min(255, c[2] + 90)})`);
  g.addColorStop(.45, `rgb(${c[0]},${c[1]},${c[2]})`);
  g.addColorStop(1, `rgb(${c[0] * .8 | 0},${c[1] * .7 | 0},${c[2] * .55 | 0})`);
  ctx.fillStyle = g;
  ctx.beginPath();
  for (const [x, y] of CUTS[cut]!) ctx.lineTo(x! * w, y! * h);
  ctx.closePath(); ctx.fill();
});
// The glint: a white-gold point in a warm bloom, with four long rays of light
// and four short ones between them. Painted once.
const glint = () => sprite('gold-glint', 128, 128, (ctx, w) => {
  const r = w / 2;
  ctx.translate(r, r);
  ctx.globalCompositeOperation = 'lighter';
  const g = ctx.createRadialGradient(0, 0, 0, 0, 0, r * .55);
  for (let i = 0; i <= 12; i++) {
    const k = i / 12;
    g.addColorStop(k, `rgba(255,${Math.round(lerp(236, 190, k))},${Math.round(lerp(190, 90, k))},${(bloom(k) * .5).toFixed(3)})`);
  }
  ctx.fillStyle = g; ctx.fillRect(-r, -r, w, w);
  for (let i = 0; i < 8; i++) {
    const long = i % 2 ? .42 : i % 4 ? .82 : 1, thin = i % 2 ? .008 : .013;
    ctx.save(); ctx.rotate(i * Math.PI / 4);
    const ray = ctx.createLinearGradient(0, 0, r * long, 0);
    ray.addColorStop(0, 'rgba(255,250,230,.95)'); ray.addColorStop(.25, 'rgba(255,222,150,.5)'); ray.addColorStop(1, 'rgba(255,190,90,0)');
    ctx.fillStyle = ray;
    ctx.beginPath(); ctx.moveTo(0, -w * thin); ctx.lineTo(r * long, 0); ctx.lineTo(0, w * thin); ctx.closePath(); ctx.fill();
    ctx.restore();
  }
  const core = ctx.createRadialGradient(0, 0, 0, 0, 0, r * .14);
  core.addColorStop(0, 'rgba(255,255,250,1)'); core.addColorStop(.4, 'rgba(255,240,200,.75)'); core.addColorStop(1, 'rgba(255,210,130,0)');
  ctx.fillStyle = core; ctx.fillRect(-r, -r, w, w);
});

// Where the dust runs thick: long soft streams, carried along with the current.
function stream(s: State, x: number, y: number, t: number) {
  const u = (x - s.ox) * .004, v = (y - s.oy) * .008;
  const n = noise3(u + .5 * noise3(u * .7, v * .7, s.seed), v, t * .03 + s.seed) * .75 + noise3(u * 2.1, v * 2.1, t * .05) * .25;
  return smooth(-.3, .5, n);
}

const goldDust: Fx<State> = {
  warm: 8,
  setup(box, rand) {
    const n = count(box, 18, 130, 340);
    const motes: Mote[] = [];
    for (let i = 0; i < n; i++) {
      // Mostly far and fine, some middling, a few close.
      const roll = rand(), depth = roll < .025 ? .92 + rand() * .08 : roll < .58 ? rand() * .35 : .35 + rand() * .55;
      motes.push({
        x: rand() * box.w, y: rand() * box.h, depth, tone: Math.min(4, Math.floor(rand() ** 1.2 * 5)), size: .65 + rand() * .7,
        flake: depth > .3 && depth <= .9 && rand() < .45, angle: rand() * TAU, cut: Math.floor(rand() * 3),
        spin: rand() * TAU, turn: (.7 + rand() * 1.8) * (rand() < .5 ? -1 : 1),
        tilt: rand() * TAU, roll: (.25 + rand() * .6) * (rand() < .5 ? -1 : 1), seed: rand() * 100,
      });
    }
    motes.sort((a, b) => a.depth - b.depth);
    // The haze is worked out on a coarse grid and drawn smoothly enlarged.
    const cell = 16, haze = document.createElement('canvas');
    haze.width = Math.ceil(box.w / cell) + 2; haze.height = Math.ceil(box.h / cell) + 2;
    return { motes, k: scaleFor(box), air: { x: 0, y: 0 }, seed: rand() * 100, ox: 0, oy: 0, haze, pixels: null, cell };
  },
  update(s, box, t, dt) {
    const { w, h } = box, k = s.k, air = s.air;
    // The current: a slow drift that wanders in direction, carrying broad eddies.
    const heading = -.22 + .44 * noise3(t * .02, s.seed, 0);
    const cx = Math.cos(heading) * 10 * k, cy = Math.sin(heading) * 10 * k - 1.5 * k;
    s.ox += cx * dt * .8; s.oy += cy * dt * .8;
    for (const m of s.motes) {
      curl(m.x * .004, m.y * .004, t * .035 + m.depth * .6, air);
      const pace = .35 + .95 * m.depth;
      m.x += (cx + air.x * 22 * k) * pace * dt;
      m.y += (cy + air.y * 16 * k + Math.sin(t * .5 + m.seed) * 2.5 * k) * pace * dt;
      m.spin += m.turn * dt; m.tilt += m.roll * dt; m.angle += m.roll * .7 * dt;
      // Round the edges, out of sight.
      const pad = m.depth > .9 ? 50 : 36;
      if (m.x < -pad) m.x += w + pad * 2; else if (m.x > w + pad) m.x -= w + pad * 2;
      if (m.y < -pad) m.y += h + pad * 2; else if (m.y > h + pad) m.y -= h + pad * 2;
    }
  },
  draw(ctx, s, box, t) {
    const { dpr } = box, k = s.k;
    ctx.globalCompositeOperation = 'lighter';
    drawHaze(ctx, s, t);

    for (const m of s.motes) {
      const d = m.depth, thick = stream(s, m.x, m.y, t);
      // Facing the light: a sharp peak in its tumble, and only some turns line up.
      const face = Math.max(0, Math.cos(m.spin)) ** 16 * (.35 + .65 * Math.max(0, Math.cos(m.tilt)) ** 2);
      if (d > .9) {
        // Close and out of focus.
        const size = (18 + 160 * (d - .9)) * k * m.size;
        dab(ctx, warm(), m.x, m.y, size * 2.2, .12 + .3 * face);
        dab(ctx, bokeh(), m.x, m.y, size, .2 + .08 * thick + .35 * face);
        continue;
      }
      const near = d / .9, size = lerp(4.5, 9, near) * k * m.size;
      // In the streams the dust is thick and bright; between them, sparser and fainter.
      const there = .35 + .65 * thick;
      // Each speck twinkles as it tumbles, flat side and edge on.
      const shine = .5 + .5 * Math.cos(m.spin * 2 + m.tilt);
      if (m.flake) {
        // Gold leaf tumbling: it narrows as it turns edge on, and brightens as it faces us.
        const open = Math.abs(Math.cos(m.spin)), fs = size * .85, lit = open * open * (.55 + .45 * shine);
        dabOval(ctx, dpr, flake(Math.min(2, m.tone), m.cut), m.x, m.y, fs * Math.max(.16, open), fs, m.angle, lerp(.55, 1, near) * (.04 + .96 * lit) * there + face * .4);
      } else {
        dab(ctx, speck(m.tone), m.x, m.y, size * (.75 + .25 * shine + .3 * face), lerp(.4, 1, near) * (.3 + .7 * shine) * there + face);
      }
      if (face > .03 && near > .15) {
        // The glint: a star of light that swells and fades as it turns.
        const g = face * lerp(.6, 1, near) * (.5 + .5 * there), star = lerp(26, 64, near) * k * (.5 + .5 * face);
        dab(ctx, glint(), m.x, m.y, star, Math.min(1, g * 1.2));
      }
    }
  },
};

// The warm haze where the dust is thickest, worked out on a coarse grid and
// drawn enlarged and smoothed.
function drawHaze(ctx: CanvasRenderingContext2D, s: State, t: number) {
  const hz = s.haze.getContext('2d');
  if (!hz) return;
  const gw = s.haze.width, gh = s.haze.height;
  if (!s.pixels || s.pixels.width !== gw) s.pixels = hz.createImageData(gw, gh);
  const px = s.pixels.data;
  for (let j = 0; j < gh; j++) for (let i = 0; i < gw; i++) {
    const v = stream(s, (i - .5) * s.cell, (j - .5) * s.cell, t), o = (j * gw + i) * 4;
    px[o] = 255; px[o + 1] = 214; px[o + 2] = 140; px[o + 3] = clamp(v * v) * 255 * .05;
  }
  hz.putImageData(s.pixels, 0, 0);
  ctx.save();
  ctx.imageSmoothingEnabled = true; ctx.imageSmoothingQuality = 'high';
  ctx.globalAlpha = 1;
  ctx.drawImage(s.haze, 1, 1, gw - 2, gh - 2, 0, 0, (gw - 2) * s.cell, (gh - 2) * s.cell);
  ctx.restore();
}
export default goldDust;
