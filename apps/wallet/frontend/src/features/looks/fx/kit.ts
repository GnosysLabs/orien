// Shared tools for the profile effects: smooth noise for organic motion,
// cached glow and flare sprites, and a few small maths helpers.
import { sprite } from './engine.ts';

export const TAU = Math.PI * 2;
export const clamp = (v: number, lo = 0, hi = 1) => v < lo ? lo : v > hi ? hi : v;
export const lerp = (a: number, b: number, k: number) => a + (b - a) * k;
/** 0 at a, 1 at b, eased in between. */
export const smooth = (a: number, b: number, v: number) => { const k = clamp((v - a) / (b - a)); return k * k * (3 - 2 * k); };
/** A value that rises from 0 and falls back to 0 over 0..1 (sine hump). */
export const hump = (k: number) => k <= 0 || k >= 1 ? 0 : Math.sin(k * Math.PI);
/** How many pieces for this box: `per` per 10,000 square CSS pixels, scaled by dense, within [min, max]. */
export const count = (box: { w: number; h: number; dense: number }, per: number, min = 0, max = 400) =>
  Math.round(clamp(box.w * box.h / 10000 * per * box.dense, min, max));

// --- Noise --------------------------------------------------------------------
// Smooth 3D value noise (-1..1). Cheap, and plenty for drifting light and
// wandering sparks. fbm adds finer layers for clouds and gas.
const PERM = new Uint8Array(512);
{
  let a = 1337;
  const r = () => { a = (a * 1103515245 + 12345) & 0x7fffffff; return a / 0x7fffffff; };
  const p = Array.from({ length: 256 }, (_, i) => i);
  for (let i = 255; i > 0; i--) { const j = Math.floor(r() * (i + 1)); [p[i], p[j]] = [p[j]!, p[i]!]; }
  for (let i = 0; i < 512; i++) PERM[i] = p[i & 255]!;
}
const VAL = new Float32Array(256).map((_, i) => ((PERM[i]! * 7919) % 256) / 127.5 - 1);
const fade = (t: number) => t * t * t * (t * (t * 6 - 15) + 10);
export function noise3(x: number, y: number, z: number) {
  const xi = Math.floor(x), yi = Math.floor(y), zi = Math.floor(z);
  const xf = x - xi, yf = y - yi, zf = z - zi;
  const X = xi & 255, Y = yi & 255, Z = zi & 255;
  const u = fade(xf), v = fade(yf), w = fade(zf);
  const h = (i: number, j: number, k: number) => VAL[PERM[PERM[PERM[X + i]! + Y + j]! + Z + k]!]!;
  const x1 = lerp(h(0, 0, 0), h(1, 0, 0), u), x2 = lerp(h(0, 1, 0), h(1, 1, 0), u);
  const x3 = lerp(h(0, 0, 1), h(1, 0, 1), u), x4 = lerp(h(0, 1, 1), h(1, 1, 1), u);
  return lerp(lerp(x1, x2, v), lerp(x3, x4, v), w);
}
export const noise2 = (x: number, y: number) => noise3(x, y, .5);
export const noise1 = (x: number) => noise3(x, .5, .5);
export function fbm(x: number, y: number, z: number, octaves = 4) {
  let sum = 0, amp = .5, f = 1, norm = 0;
  for (let i = 0; i < octaves; i++) { sum += noise3(x * f, y * f, z * f) * amp; norm += amp; amp *= .5; f *= 2.03; }
  return sum / norm;
}

// --- Colour -------------------------------------------------------------------
export type RGB = [number, number, number];
export function rgb(hex: string): RGB {
  const n = parseInt(hex.replace('#', '').slice(0, 6), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}
export const css = (c: RGB, a = 1) => `rgba(${c[0] | 0},${c[1] | 0},${c[2] | 0},${a})`;
export const mix = (a: RGB, b: RGB, k: number): RGB => [lerp(a[0], b[0], k), lerp(a[1], b[1], k), lerp(a[2], b[2], k)];

// --- Sprites ------------------------------------------------------------------
// All sprites are painted at a fixed resolution and scaled on use. Call these
// each frame; they're cached (and repainted if the web engine drops them).

/** A soft round glow: bright core fading smoothly to nothing. `core` 0..1 is how
 *  much of the radius stays near full brightness. */
export function glow(color: string, core = .15, res = 64) {
  return sprite(`glow:${color}:${core}:${res}`, res, res, (ctx, w) => {
    const r = w / 2, c = rgb(color), g = ctx.createRadialGradient(r, r, 0, r, r, r);
    g.addColorStop(0, css(c, 1));
    g.addColorStop(core, css(c, .85));
    // Roughly Gaussian: no hard edge anywhere.
    for (const [k, a] of [[.35, .42], [.55, .16], [.75, .05], [1, 0]] as const) g.addColorStop(Math.max(core + .01, k), css(c, a));
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
  });
}

/** A tiny bright point with a soft halo, white-hot in the middle and tinted around. */
export function spark(color: string, res = 48) {
  return sprite(`spark:${color}:${res}`, res, res, (ctx, w) => {
    const r = w / 2, c = rgb(color), g = ctx.createRadialGradient(r, r, 0, r, r, r);
    g.addColorStop(0, 'rgba(255,255,255,1)');
    g.addColorStop(.08, 'rgba(255,255,255,.95)');
    g.addColorStop(.16, css(c, .75));
    g.addColorStop(.34, css(c, .22));
    g.addColorStop(.6, css(c, .06));
    g.addColorStop(1, css(c, 0));
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
  });
}

/** A star flare: soft core plus thin light spikes (4 or 6), like light through a lens. */
export function flare(color: string, spikes = 4, res = 96) {
  return sprite(`flare:${color}:${spikes}:${res}`, res, res, (ctx, w) => {
    const r = w / 2, c = rgb(color);
    ctx.drawImage(spark(color, res), 0, 0, res, res, 0, 0, w, w);
    ctx.globalCompositeOperation = 'lighter';
    ctx.translate(r, r);
    for (let i = 0; i < spikes; i++) {
      ctx.save();
      ctx.rotate(i * Math.PI / spikes * 2 + (spikes === 4 ? 0 : Math.PI / 2));
      const long = spikes === 4 ? (i % 2 ? .78 : 1) : 1;
      const g = ctx.createLinearGradient(0, 0, r * long, 0);
      g.addColorStop(0, 'rgba(255,255,255,.9)'); g.addColorStop(.25, css(c, .45)); g.addColorStop(1, css(c, 0));
      ctx.fillStyle = g;
      ctx.beginPath(); ctx.moveTo(0, -w * .012); ctx.lineTo(r * long, 0); ctx.lineTo(0, w * .012); ctx.closePath(); ctx.fill();
      ctx.restore();
    }
  });
}

/** Fade what's been drawn towards the bottom (or top) of the box, so light and
 *  fields keep clear of the name and avatar below. Call last in draw(). */
export function fadeOut(ctx: CanvasRenderingContext2D, box: { w: number; h: number }, from: number, to: number) {
  ctx.save();
  ctx.globalCompositeOperation = 'destination-in';
  ctx.globalAlpha = 1;
  const g = ctx.createLinearGradient(0, from * box.h, 0, to * box.h);
  g.addColorStop(0, '#000'); g.addColorStop(1, 'rgba(0,0,0,0)');
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, box.w, box.h);
  ctx.restore();
}
