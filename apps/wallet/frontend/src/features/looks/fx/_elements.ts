// Shared pieces for the elemental effects (thunderstorm, hellfire, neon
// horizon): fast smooth noise read from a table, and small "fields" that are
// worked out cell by cell, a few CSS pixels per cell, then stretched over the
// box so fire and cloud come out soft.

// --- Fast noise -----------------------------------------------------------------
// Smooth gradient noise, worked out once into a 256 x 256 table that wraps at
// the edges, then read back with a straight blend between neighbours. Reading
// the table is several times cheaper than kit's noise3, which matters when a
// fire or a cloud asks for thousands of values a frame. One unit is one bump
// of the noise; the pattern repeats every 32 units, so callers mix two or more
// scales (and push one through the other) to hide that.
const SIZE = 256, CELLS = 32, PER = SIZE / CELLS;
let table: Float32Array | undefined;

function build() {
  // A wrapping grid of random gradient directions.
  let a = 0x9e3779b9;
  const r = () => { a = (Math.imul(a ^ (a >>> 15), 0x2c1b3c6d) + 0x6d2b79f5) >>> 0; return a / 4294967296; };
  const gx = new Float32Array(CELLS * CELLS), gy = new Float32Array(CELLS * CELLS);
  for (let i = 0; i < CELLS * CELLS; i++) { const k = r() * Math.PI * 2; gx[i] = Math.cos(k); gy[i] = Math.sin(k); }
  const fade = (t: number) => t * t * t * (t * (t * 6 - 15) + 10);
  const out = new Float32Array(SIZE * SIZE);
  let lo = Infinity, hi = -Infinity;
  for (let y = 0; y < SIZE; y++) {
    const cy = Math.floor(y / PER), fy = y / PER - cy, v = fade(fy);
    const r0 = cy * CELLS, r1 = ((cy + 1) % CELLS) * CELLS;
    for (let x = 0; x < SIZE; x++) {
      const cx = Math.floor(x / PER), fx = x / PER - cx, u = fade(fx), cx1 = (cx + 1) % CELLS;
      // Each corner's gradient, dotted with the way to this point.
      const n00 = gx[r0 + cx]! * fx + gy[r0 + cx]! * fy, n10 = gx[r0 + cx1]! * (fx - 1) + gy[r0 + cx1]! * fy;
      const n01 = gx[r1 + cx]! * fx + gy[r1 + cx]! * (fy - 1), n11 = gx[r1 + cx1]! * (fx - 1) + gy[r1 + cx1]! * (fy - 1);
      const top = n00 + (n10 - n00) * u, bottom = n01 + (n11 - n01) * u, n = top + (bottom - top) * v;
      out[y * SIZE + x] = n;
      if (n < lo) lo = n; if (n > hi) hi = n;
    }
  }
  // Stretch to 0..1.
  for (let i = 0; i < out.length; i++) out[i] = (out[i]! - lo) / (hi - lo);
  return out;
}

/** Smooth noise, 0..1 (mostly .3 to .7), at x, y in noise units. */
export function tn(x: number, y: number) {
  const t = table ?? (table = build());
  const px = x * PER, py = y * PER;
  const xi = Math.floor(px), yi = Math.floor(py), fx = px - xi, fy = py - yi;
  const x0 = xi & 255, y0 = (yi & 255) << 8, x1 = (x0 + 1) & 255, y1 = (y0 + 256) & 0xff00;
  const a = t[y0 + x0]!, b = t[y0 + x1]!, c = t[y1 + x0]!, d = t[y1 + x1]!;
  return a + (b - a) * fx + (c - a + (a - b - c + d) * fx) * fy;
}

/** Two or more layers of tn, each finer and weaker: rolling, cloudy detail. 0..1. */
export function tfbm(x: number, y: number, octaves = 3) {
  let sum = 0, amp = .5, norm = 0, f = 1;
  for (let i = 0; i < octaves; i++) {
    // Each layer is nudged sideways so the layers' repeats never line up.
    sum += tn(x * f + i * 7.31, y * f - i * 3.17) * amp;
    norm += amp; amp *= .5; f *= 2.07;
  }
  return sum / norm;
}

// --- Fields ----------------------------------------------------------------------
// A small canvas whose pixels are written directly: one pixel per cell, packed
// as 32-bit numbers (red in the low byte, as every phone and computer stores
// them). Shown with show(), then stretched over the box with drawImage. It's
// repainted every frame, so it's safe to keep in an effect's state.
export type Field = { canvas: HTMLCanvasElement; img: ImageData; px: Uint32Array; w: number; h: number };

export function field(w: number, h: number): Field {
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, w); canvas.height = Math.max(1, h);
  const img = new ImageData(canvas.width, canvas.height);
  return { canvas, img, px: new Uint32Array(img.data.buffer), w: canvas.width, h: canvas.height };
}

/** Copy the cells onto the field's canvas. */
export function show(f: Field) {
  f.canvas.getContext('2d')?.putImageData(f.img, 0, 0);
}

/** A colour, packed for a field. Channels 0..255, alpha 0..1. */
export const pack = (r: number, g: number, b: number, a = 1) =>
  ((Math.round(a * 255) << 24) | (Math.round(b) << 16) | (Math.round(g) << 8) | Math.round(r)) >>> 0;

/** A colour ramp in 256 steps for a field, from stops [at 0..1, r, g, b, alpha 0..1]. */
export function ramp(stops: [number, number, number, number, number][]) {
  const out = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    const k = i / 255;
    let j = 0;
    while (j < stops.length - 2 && stops[j + 1]![0] < k) j++;
    const [k0, r0, g0, b0, a0] = stops[j]!, [k1, r1, g1, b1, a1] = stops[j + 1]!;
    const m = Math.min(1, Math.max(0, (k - k0) / (k1 - k0 || 1)));
    out[i] = pack(r0 + (r1 - r0) * m, g0 + (g1 - g0) * m, b0 + (b1 - b0) * m, a0 + (a1 - a0) * m);
  }
  return out;
}
