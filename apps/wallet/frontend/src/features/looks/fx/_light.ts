// Shared by the light effects (aurora, sunbeams, nebula, lagoon): a small
// buffer of light that an effect adds into, which is then tone mapped like a
// camera would (bright overlaps roll off to white instead of clipping), given
// a soft bloom, dithered so dark gradients don't band, and stretched over the
// box. Light is soft, so the buffer is a fraction of the box's size.
//
// Not an effect itself: the default export is only there for the preview
// build, which imports every file in this folder.

export type Field = {
  /** Buffer size, and CSS pixels per buffer pixel across and down. */
  bw: number; bh: number; sx: number; sy: number;
  /** Light, three numbers (red, green, blue) per buffer pixel. 1 is bright. */
  rgb: Float32Array;
  canvas: HTMLCanvasElement; img: ImageData | null;
  /** Smaller and smaller copies of the light, spread wide for the bloom. */
  soft: HTMLCanvasElement; softer: HTMLCanvasElement;
  frame: number;
};

/** A light buffer for a box, `sx` by `sy` CSS pixels per buffer pixel. */
export function field(box: { w: number; h: number }, sx: number, sy = sx): Field {
  const bw = Math.max(4, Math.ceil(box.w / sx)), bh = Math.max(4, Math.ceil(box.h / sy));
  const make = (w: number, h: number) => { const c = document.createElement('canvas'); c.width = Math.max(2, Math.ceil(w)); c.height = Math.max(2, Math.ceil(h)); return c; };
  // The bloom copies are sized from the box, so the glow spreads the same
  // whatever the buffer's size: about 10 and 26 CSS pixels.
  return {
    bw, bh, sx: box.w / bw, sy: box.h / bh, rgb: new Float32Array(bw * bh * 3),
    canvas: make(bw, bh), img: null, soft: make(box.w / 10, box.h / 10), softer: make(box.w / 26, box.h / 26), frame: 0,
  };
}

// Tone curve: light in, 0..255 out. A soft shoulder (1 - e^-x) so overlaps
// glow white-hot without clipping, then to screen brightness (gamma), which
// lifts the soft tails of the light so glows look luminous, not dull. The
// table is read by the square root of the light, so faint light has as many
// steps as bright light and dark fades don't band.
// `gamma` below 2.2 keeps more contrast between bright and faint light, and
// `toe` sinks the faintest light to black, so faint tails don't fog the box.
const STEPS = 2048, TOP = 9, ROOT = STEPS / Math.sqrt(TOP);
const curves = new Map<string, Float32Array>();
function curve(gamma: number, toe: number) {
  let found = curves.get(gamma + ':' + toe);
  if (!found) {
    found = new Float32Array(STEPS + 1);
    for (let i = 0; i <= STEPS; i++) {
      const x = (i / ROOT) ** 2;
      found[i] = 255 * Math.pow(1 - Math.exp(-x * x / (x + toe)), 1 / gamma);
    }
    curves.set(gamma + ':' + toe, found);
  }
  return found;
}
// Dither: a fixed run of small random numbers, read from a different place each frame.
const DITHER = new Float32Array(8192 + 4);
{
  let a = 99;
  for (let i = 0; i < DITHER.length; i++) { a = (a * 1103515245 + 12345) & 0x7fffffff; DITHER[i] = a / 0x7fffffff - .5; }
}

export type Look = {
  /** Brightness the light is shown at. Default 1. */
  exposure?: number;
  /** Tone curve: 2.2 lifts faint light most, lower keeps more contrast. Default 2.2. */
  gamma?: number;
  /** How much the faintest light is pushed down to black. Default .004. */
  toe?: number;
  /** How much bloom is added: [close glow, wide glow]. Default none. */
  bloom?: [number, number];
  /** Multiplier per buffer pixel, to keep light off the avatar and name or fade edges. */
  mask?: Float32Array;
  /** Most opacity the light may cover the banner with (0..1). Default 1. */
  cover?: number;
};

/** Tone map the light and draw it over the whole box. */
export function present(ctx: CanvasRenderingContext2D, f: Field, box: { w: number; h: number }, look: Look = {}) {
  const fctx = f.canvas.getContext('2d');
  if (!fctx) return;
  const { bw, bh, rgb } = f;
  if (!f.img || f.img.width !== bw) f.img = fctx.createImageData(bw, bh);
  // One 32-bit write per pixel (red in the low byte: every device we run on is little-endian).
  const out = new Uint32Array(f.img.data.buffer);
  const CURVE = curve(look.gamma ?? 2.2, look.toe ?? .004);
  const ex = look.exposure ?? 1, mask = look.mask, cover = look.cover ?? 1, opaque = cover * 253;
  let d = (f.frame++ * 1777) & 4095;
  for (let p = 0, n = bw * bh; p < n; p++) {
    const i = p * 3, m = mask ? mask[p]! * ex : ex;
    const r = rgb[i]! * m, g = rgb[i + 1]! * m, b = rgb[i + 2]! * m;
    if (r + g + b < 1e-5) { out[p] = 0; continue; }
    const ri = Math.sqrt(r) * ROOT, gi = Math.sqrt(g) * ROOT, bi = Math.sqrt(b) * ROOT;
    const R = CURVE[ri < STEPS ? ri | 0 : STEPS]!, G = CURVE[gi < STEPS ? gi | 0 : STEPS]!, B = CURVE[bi < STEPS ? bi | 0 : STEPS]!;
    // Light covers the banner as much as its brightest channel: on black it
    // looks exactly like added light, over a photo it still reads.
    const a = R > G ? (R > B ? R : B) : (G > B ? G : B);
    if (a < .5) { out[p] = 0; continue; }
    // Packed alpha, blue, green, red; kept a hair under 256 so dither can't overflow.
    const k = 254 / a;
    d = (d + 4) & 8191;
    out[p] = ((a * opaque / 255 + .5 + DITHER[d]! * 1.5) << 24) | ((B * k + .5 + DITHER[d + 1]!) << 16) | ((G * k + .5 + DITHER[d + 2]!) << 8) | (R * k + .5 + DITHER[d + 3]!);
  }
  fctx.putImageData(f.img, 0, 0);
  ctx.save();
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(f.canvas, 0, 0, bw, bh, 0, 0, box.w, box.h);
  const bloom = look.bloom;
  if (bloom) {
    // Bloom: the light shrunk twice (which blurs it) and laid back over, wide and faint.
    const { soft, softer } = f, a = soft.getContext('2d'), b = softer.getContext('2d');
    if (a && b) {
      a.clearRect(0, 0, soft.width, soft.height); a.imageSmoothingQuality = 'high';
      a.drawImage(f.canvas, 0, 0, soft.width, soft.height);
      b.clearRect(0, 0, softer.width, softer.height); b.imageSmoothingQuality = 'high';
      b.drawImage(soft, 0, 0, softer.width, softer.height);
      ctx.globalCompositeOperation = 'lighter';
      ctx.globalAlpha = Math.min(1, bloom[0] * cover); ctx.drawImage(soft, 0, 0, box.w, box.h);
      ctx.globalAlpha = Math.min(1, bloom[1] * cover); ctx.drawImage(softer, 0, 0, box.w, box.h);
    }
  }
  ctx.restore();
}

/** Clear the light buffer for a new frame. */
export const clear = (f: Field) => f.rgb.fill(0);
