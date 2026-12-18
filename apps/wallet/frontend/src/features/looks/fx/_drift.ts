// Shared by the drifting effects (snowfall, confetti, petals, autumn leaves,
// bubbles): turning a flat piece in 3D, and softening a sprite as a lens
// blurs what's out of focus.
//
// Not an effect itself: the default export is only there for the preview
// build, which imports every file in this folder.

/** A direction, made one long. */
export function norm(v: number[]) {
  const l = Math.hypot(v[0]!, v[1]!, v[2]!);
  return [v[0]! / l, v[1]! / l, v[2]! / l] as const;
}

/** Where a flat piece's width (u), length (v) and face (n) point once turned
 *  by spin (in the picture) * flip (about its width) * roll (about its
 *  length). x is right, y down, z towards us. Draw the piece with
 *  setTransform(u.x, u.y, v.x, v.y, ...): seen edge-on it narrows to a sliver. */
export function orient(spin: number, flip: number, roll: number) {
  const cs = Math.cos(spin), ss = Math.sin(spin), cf = Math.cos(flip), sf = Math.sin(flip), cr = Math.cos(roll), sr = Math.sin(roll);
  return {
    ux: cs * cr - ss * sf * sr, uy: ss * cr + cs * sf * sr,
    vx: -ss * cf, vy: cs * cf,
    nx: cs * sr + ss * sf * cr, ny: ss * sr - cs * sf * cr, nz: cf * cr,
  };
}

/** Blur image data in place: three box blurs, which add up to a smooth
 *  Gaussian of about `radius` pixels. For painting sprites once (it's too
 *  slow for every frame), and works where canvas filters don't (Safari). */
export function soften(image: ImageData, radius: number) {
  const r = Math.round(radius), w = image.width, h = image.height;
  if (r < 1) return;
  const d = image.data, n = w * h;
  // Premultiplied, so colour doesn't bleed dark from the transparent edges.
  const ch = [new Float32Array(n), new Float32Array(n), new Float32Array(n), new Float32Array(n)] as const;
  for (let i = 0; i < n; i++) {
    const a = d[i * 4 + 3]! / 255;
    ch[0][i] = d[i * 4]! * a; ch[1][i] = d[i * 4 + 1]! * a; ch[2][i] = d[i * 4 + 2]! * a; ch[3][i] = a;
  }
  const line = new Float32Array(Math.max(w, h)), span = 2 * r + 1;
  const pass = (c: Float32Array, len: number, lines: number, step: number, next: number) => {
    for (let l = 0; l < lines; l++) {
      const o = l * next;
      for (let i = 0; i < len; i++) line[i] = c[o + i * step]!;
      let sum = 0;
      for (let i = 0; i < r && i < len; i++) sum += line[i]!;
      for (let i = 0; i < len; i++) {
        if (i + r < len) sum += line[i + r]!;
        if (i - r - 1 >= 0) sum -= line[i - r - 1]!;
        c[o + i * step] = sum / span;
      }
    }
  };
  for (const c of ch) for (let k = 0; k < 3; k++) { pass(c, w, h, 1, w); pass(c, h, w, w, 1); }
  for (let i = 0; i < n; i++) {
    const a = ch[3][i]!, inv = a > 1e-4 ? 1 / a : 0;
    d[i * 4] = ch[0][i]! * inv; d[i * 4 + 1] = ch[1][i]! * inv; d[i * 4 + 2] = ch[2][i]! * inv; d[i * 4 + 3] = a * 255;
  }
}

/** Blur what's been painted on a sprite's canvas so far. */
export function softenCanvas(ctx: CanvasRenderingContext2D, w: number, h: number, radius: number) {
  if (Math.round(radius) < 1) return;
  const image = ctx.getImageData(0, 0, w, h);
  soften(image, radius);
  ctx.putImageData(image, 0, 0);
}
