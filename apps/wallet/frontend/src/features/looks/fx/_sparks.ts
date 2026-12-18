// Shared pieces for the spark effects (fireflies, embers, gold dust, diamond
// dust, spirit wisps): swirling air from curl noise, and cached sprites for
// luminous points, soft out-of-focus discs and light streaks.
import { GAP, sprite } from './engine.ts';
import { clamp, noise3 } from './kit.ts';

/** Like the engine's `stamp`: draw sprite `image` centred on x, y, `size` CSS
 *  px wide. It leaves out the sprite's last real column too, so the marker
 *  pixel the engine keeps beside it never bleeds in when a sprite is drawn
 *  much bigger than it was painted (a faint grey square at its corner). */
export function dab(ctx: CanvasRenderingContext2D, image: HTMLCanvasElement, x: number, y: number, size: number, alpha = 1) {
  if (alpha <= .003 || size <= .05) return;
  const w = image.width - GAP, h = image.height, s = size / w;
  ctx.globalAlpha = Math.min(1, alpha);
  ctx.drawImage(image, 0, 0, w, h, x - w * s / 2, y - h * s / 2, w * s, h * s);
}

/** `dab`, squashed or stretched: `sx` by `sy` CSS px, turned by `turn` radians.
 *  Leaves the transform at the plain dpr scale. */
export function dabOval(ctx: CanvasRenderingContext2D, dpr: number, image: HTMLCanvasElement, x: number, y: number, sx: number, sy: number, turn: number, alpha = 1) {
  if (alpha <= .003 || sx <= .05 || sy <= .05) return;
  const c = Math.cos(turn) * dpr, s = Math.sin(turn) * dpr;
  ctx.setTransform(c, s, -s, c, x * dpr, y * dpr);
  ctx.globalAlpha = Math.min(1, alpha);
  ctx.drawImage(image, 0, 0, image.width - GAP, image.height, -sx / 2, -sy / 2, sx, sy);
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
}

/** Swirling air at x, y (in noise units) and time z: the curl of smooth noise,
 *  so it eddies and curls without bunching things up or emptying patches.
 *  Writes roughly -1..1 into `out`. */
export function curl(x: number, y: number, z: number, out: { x: number; y: number }) {
  const e = .08;
  const dx = noise3(x + e, y, z) - noise3(x - e, y, z);
  const dy = noise3(x, y + e, z) - noise3(x, y - e, z);
  out.x = dy / (4 * e); out.y = -dx / (4 * e);
  return out;
}

/** A round sprite painted from a function of the radius: `paint(r)` gives
 *  [red, green, blue, alpha] at r (0 centre .. 1 edge). Stops are packed
 *  towards the centre so sharp cores stay smooth. */
export function radial(key: string, res: number, paint: (r: number) => [number, number, number, number], stops = 28) {
  return sprite('sparks:' + key, res, res, (ctx, w) => {
    const r = w / 2, g = ctx.createRadialGradient(r, r, 0, r, r, r);
    for (let i = 0; i <= stops; i++) {
      const k = (i / stops) ** 1.6, [cr, cg, cb, a] = paint(k);
      g.addColorStop(k, `rgba(${Math.round(cr)},${Math.round(cg)},${Math.round(cb)},${clamp(a).toFixed(4)})`);
    }
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
  });
}

/** Real light spreads with a bright core and a long soft tail, not a flat
 *  disc. 0 at the edge, 1 at the centre; `core` sets how tight the hot centre is. */
export function falloff(r: number, core: number) {
  const f = (v: number) => 1 / (1 + (v / core) ** 2);
  const edge = f(1);
  return clamp((f(r) - edge) / (1 - edge)) * (1 - r * r) ** 2;
}

/** A wide glow: a brighter middle with a broad soft skirt, gone by the edge. */
export function bloom(r: number) {
  return (.5 * Math.exp(-r * r / .03) + .5 * Math.exp(-r * r / .14)) * (1 - r * r) ** 2;
}

/** A soft stroke of light, drawn along +x: bright along its middle, soft at
 *  the sides and both ends. Stretched between two points by `beam`. */
export function streak(key: string, color: [number, number, number], res = 64) {
  return sprite('sparks:streak:' + key, res, res / 4, (ctx, w, h) => {
    const [r, g, b] = color;
    const across = ctx.createLinearGradient(0, 0, 0, h);
    for (let i = 0; i <= 12; i++) {
      const k = i / 12, d = Math.abs(k - .5) * 2;
      across.addColorStop(k, `rgba(${r},${g},${b},${(Math.exp(-d * d * 5) * (1 - d * d)).toFixed(4)})`);
    }
    ctx.fillStyle = across; ctx.fillRect(0, 0, w, h);
    // Soft rounded ends, a quarter of the length each.
    ctx.globalCompositeOperation = 'destination-in';
    const along = ctx.createLinearGradient(0, 0, w, 0);
    along.addColorStop(0, 'rgba(0,0,0,0)'); along.addColorStop(.25, '#000'); along.addColorStop(.75, '#000'); along.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = along; ctx.fillRect(0, 0, w, h);
  });
}

/** Draw a `streak` sprite from (x1, y1) to (x2, y2), `thick` CSS px across.
 *  The soft ends reach past both points so joined pieces run smoothly.
 *  Leaves the transform at the plain dpr scale. */
export function beam(ctx: CanvasRenderingContext2D, dpr: number, image: HTMLCanvasElement,
  x1: number, y1: number, x2: number, y2: number, thick: number, alpha: number) {
  const dx = x2 - x1, dy = y2 - y1, len = Math.sqrt(dx * dx + dy * dy);
  if (alpha <= .004 || thick <= .05) return;
  const c = len > .001 ? dx / len : 1, s = len > .001 ? dy / len : 0, cap = thick;
  ctx.setTransform(c * dpr, s * dpr, -s * dpr, c * dpr, x1 * dpr, y1 * dpr);
  ctx.globalAlpha = Math.min(1, alpha);
  ctx.drawImage(image, 0, 0, image.width - GAP, image.height, -cap, -thick / 2, len + cap * 2, thick);
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
}

/** How big things should be drawn for this box, 1 on a desktop profile
 *  header and smaller on cards and shop tiles. */
export const scaleFor = (box: { w: number; h: number }) => clamp(Math.sqrt(Math.min(box.w / 760, box.h / 240)), .62, 1.1);
