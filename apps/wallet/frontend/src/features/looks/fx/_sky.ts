// Shared pieces for the night-sky effects (starfall, constellations,
// fireworks): star colours, star and streak sprites, and a layered star field
// with a faint milky band. Not an effect itself.
import { GAP, sprite, stamp, type Box } from './engine.ts';
import { clamp, css, fbm, noise1, rgb, smooth, TAU, type RGB } from './kit.ts';

// --- Little helpers ------------------------------------------------------------

/** A steady random number 0..1 from whole numbers, for things that must look
 *  random but stay the same on every screen and at every frame rate. */
export function hash(a: number, b = 0, c = 0) {
  let h = Math.imul(a | 0, 0x27d4eb2d) ^ Math.imul(b | 0, 0x165667b1) ^ Math.imul(c | 0, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}
/** A gap of time that feels natural: mostly near `mean`, now and then much longer or shorter. */
export const gap = (rand: () => number, min: number, mean: number, max: number) =>
  clamp(min - Math.log(1 - rand() * .999) * (mean - min), min, max);
export const pick = <T>(rand: () => number, list: readonly T[]) => list[Math.floor(rand() * list.length) % list.length]!;

// Star colours by temperature: hot blue-white through white and yellow to
// cool orange. Most stars sit near white.
export const STAR_TINTS = ['#b8ccff', '#cfdcff', '#e6ecff', '#fff6ec', '#fff0d6', '#ffe2b8', '#ffcf98', '#ffb990'] as const;
export function starTint(rand: () => number) {
  const k = rand();
  return STAR_TINTS[k < .14 ? 0 : k < .32 ? 1 : k < .55 ? 2 : k < .72 ? 3 : k < .84 ? 4 : k < .92 ? 5 : k < .975 ? 6 : 7]!;
}

// --- Sprites -------------------------------------------------------------------

/** A star seen by eye: a crisp white-hot point with a small tinted halo. */
export function point(color: string) {
  return sprite('sky-point:' + color, 32, 32, (ctx, w) => {
    const r = w / 2, c = rgb(color), g = ctx.createRadialGradient(r, r, 0, r, r, r);
    g.addColorStop(0, 'rgba(255,255,255,1)');
    g.addColorStop(.07, 'rgba(255,255,255,.95)');
    g.addColorStop(.14, css(c, .62));
    g.addColorStop(.26, css(c, .2));
    g.addColorStop(.45, css(c, .06));
    g.addColorStop(.7, css(c, .015));
    g.addColorStop(1, css(c, 0));
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
  });
}

/** A bright star through a lens: a soft wide halo, a hot core and four fine
 *  diffraction spikes that thin to nothing. */
export function cross(color: string) {
  return sprite('sky-cross:' + color, 128, 128, (ctx, w) => {
    const r = w / 2, c = rgb(color);
    let g = ctx.createRadialGradient(r, r, 0, r, r, r);
    g.addColorStop(0, css(c, .5)); g.addColorStop(.08, css(c, .26)); g.addColorStop(.2, css(c, .08)); g.addColorStop(.45, css(c, .02)); g.addColorStop(1, css(c, 0));
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
    ctx.globalCompositeOperation = 'lighter';
    ctx.translate(r, r);
    for (let i = 0; i < 4; i++) {
      ctx.save();
      ctx.rotate(i * Math.PI / 2);
      const long = i % 2 ? .8 : 1, thick = w * .02;
      g = ctx.createLinearGradient(0, 0, r * long, 0);
      g.addColorStop(0, 'rgba(255,255,255,.9)'); g.addColorStop(.1, css(c, .62)); g.addColorStop(.4, css(c, .2)); g.addColorStop(1, css(c, 0));
      ctx.fillStyle = g;
      ctx.beginPath(); ctx.moveTo(0, -thick); ctx.quadraticCurveTo(r * .25, -thick * .2, r * long, 0);
      ctx.quadraticCurveTo(r * .25, thick * .2, 0, thick); ctx.closePath(); ctx.fill();
      ctx.restore();
    }
    g = ctx.createRadialGradient(0, 0, 0, 0, 0, r * .16);
    g.addColorStop(0, 'rgba(255,255,255,1)'); g.addColorStop(.25, 'rgba(255,255,255,.92)'); g.addColorStop(.5, css(c, .5));
    g.addColorStop(1, css(c, 0));
    ctx.fillStyle = g; ctx.fillRect(-r * .16, -r * .16, r * .32, r * .32);
  });
}

/** A tapering streak of light, its bright head at the right-hand end. Drawn
 *  stretched along a path for meteor tails and trains. `core` is how much of
 *  its height is a white-hot centre line. */
export function streak(color: string, core = .18) {
  return sprite(`sky-streak:${color}:${core}`, 256, 40, (ctx, w, h) => {
    const c = rgb(color), mid = h / 2;
    for (let x = 0; x < w; x++) {
      const u = (x + .5) / w;
      // Fades in from the far end, brightest just behind the head, and the head end rounds off.
      const a = Math.pow(u, 1.7) * smooth(1, .965, u);
      if (a < .002) continue;
      const half = mid * (.16 + .84 * Math.pow(u, .6));
      const g = ctx.createLinearGradient(0, mid - half, 0, mid + half);
      const hot = core * (.4 + .6 * u);
      g.addColorStop(0, css(c, 0));
      g.addColorStop(.5 - hot * .5 - .14, css(c, a * .22));
      g.addColorStop(.5 - hot * .5, css(c, a * .7));
      g.addColorStop(.5, `rgba(255,255,255,${a})`);
      g.addColorStop(.5 + hot * .5, css(c, a * .7));
      g.addColorStop(.5 + hot * .5 + .14, css(c, a * .22));
      g.addColorStop(1, css(c, 0));
      ctx.fillStyle = g; ctx.fillRect(x, mid - half, 1, half * 2);
    }
  });
}

/** Draw `image` stretched from (x0, y0) to (x1, y1), `thick` CSS px across. */
export function along(ctx: CanvasRenderingContext2D, image: HTMLCanvasElement, x0: number, y0: number, x1: number, y1: number, thick: number, alpha: number) {
  const dx = x1 - x0, dy = y1 - y0, len = Math.hypot(dx, dy);
  if (alpha <= .003 || len < .5) return;
  ctx.save();
  ctx.translate(x1, y1); ctx.rotate(Math.atan2(dy, dx));
  ctx.globalAlpha = Math.min(1, alpha);
  ctx.drawImage(image, 0, 0, image.width - GAP, image.height, -len, -thick / 2, len, thick);
  ctx.restore();
}

// --- The star field ------------------------------------------------------------
// Three layers: hundreds of faint stars and a milky band, painted once into a
// cached picture; medium stars that twinkle; and a few bright ones with spikes.
// With `wrap` the field tiles sideways, so it can drift slowly.

export type Star = { x: number; y: number; size: number; a: number; c: string; ph: number; sp: number; deep: number };
export type Field = {
  key: string; w: number; h: number; dpr: number; wrap: boolean;
  faint: Star[]; mid: Star[]; bright: Star[];
  band: Float32Array | null; tone: Float32Array | null; bw: number; bh: number; glow: number; tint: number;
  clouds: { x: number; y: number; rx: number; ry: number; c: string; a: number }[];
};
export type FieldOptions = {
  /** Cache name: unique to the effect. */
  key: string;
  /** Pieces per 10,000 px² at dense 1: faint, medium, bright. */
  faint: number; mid: number; bright: number;
  /** How strong the milky band is, 0 for none. */
  band: number;
  /** Tile sideways so it can drift. */
  wrap?: boolean;
  /** Where the band crosses: its height at the left and right edges (0..1,
   *  or beyond for a steep band), and how wide it is. Not with `wrap`. */
  from?: number; to?: number; width?: number;
  /** Keep bright stars off this spot (the avatar and name). */
  clear?: (x: number, y: number) => boolean;
  /** How much night-blue to lay over the banner behind the stars, 0..1. */
  tint?: number;
  /** Faint clouds of colour (distant nebulae) behind the stars. */
  clouds?: number;
};

/** Where the avatar and name usually sit on a profile header: the middle-left. */
export const nameSpot = (box: { w: number; h: number }) => (x: number, y: number) =>
  x < Math.min(box.w * .42, 330) && y > box.h * .22 && y < box.h * .82;

export function field(box: Box, rand: () => number, o: FieldOptions): Field {
  const { w, h } = box;
  const area = w * h / 10000 * box.dense;
  // The band: a soft river of light crossing the sky, mottled with star
  // clouds, a dark rift of dust along it, brightest and warmest at a bulge.
  let band: Float32Array | null = null, tone: Float32Array | null = null;
  const bw = Math.max(8, Math.ceil(w / 5)), bh = Math.max(4, Math.ceil(h / 5));
  if (o.band > 0) {
    band = new Float32Array(bw * bh); tone = new Float32Array(bw * bh);
    const from = o.from ?? .15, to = o.to ?? .75, seed = rand() * 50, bulge = .55 + .2 * rand();
    // Along and across the band, in CSS px.
    const x0 = 0, y0 = from * h, len = Math.hypot(w, (to - from) * h), ax = w / len, ay = (to - from) * h / len;
    const width = (o.width ?? .3) * Math.min(h, w * .4), scale = 1 / Math.min(h, w * .4);
    for (let j = 0; j < bh; j++) for (let i = 0; i < bw; i++) {
      const px = (i + .5) / bw * w - x0, py = (j + .5) / bh * h - y0;
      const along = (px * ax + py * ay) * scale, across = (py * ax - px * ay) * scale;
      const lenK = along / (len * scale);
      const swell = 1 + .55 * Math.exp(-Math.pow((lenK - bulge) / .16, 2));
      const wob = .12 * fbm(along * .9 + seed, 3, 1, 2);
      const d = (across / (width * scale) - wob) / swell;
      const body = Math.exp(-d * d * 1.5);
      if (body < .01) continue;
      // Star clouds: stretched along the band, finer across it.
      const cloud = clamp(.55 + .6 * fbm(along * 1.6 + seed, across * 4.2, 9, 4));
      const rift = Math.exp(-Math.pow((d + .12 - .35 * fbm(along * 1.2, 4 + seed, 2, 2)) / .26, 2)) * clamp(.35 + .9 * fbm(along * 3.2 + 7, across * 6, 5, 3));
      band[j * bw + i] = clamp(body * (.3 + .8 * cloud) * (1 - .78 * clamp(rift * 1.25)) * (.7 + .3 * swell));
      tone[j * bw + i] = clamp(.45 + .8 * fbm(along * 1.1 + 30, across * 2, seed, 2) + (swell - 1) * .9);
    }
  }
  const density = (x: number, y: number) => band ? band[clamp(Math.floor(y / h * bh), 0, bh - 1) * bw + clamp(Math.floor(x / w * bw), 0, bw - 1)]! : 0;

  const make = (size: number, a: number, x = rand() * w, y = rand() * h): Star => ({
    x, y, size, a, c: starTint(rand), ph: rand() * 100, sp: .6 + rand() * 1.4, deep: rand(),
  });
  const faint: Star[] = [];
  // Faint stars, thicker in the band, and a fine dust of fainter ones that
  // gathers almost only in the band, which gives it its grain.
  const nFaint = Math.round(area * o.faint), nDust = Math.round(area * o.faint * 1.6 * o.band);
  for (let k = 0; k < nFaint * 3 && faint.length < nFaint; k++) {
    const x = rand() * w, y = rand() * h;
    if (rand() > .4 + .6 * density(x, y) * o.band * 1.6) continue;
    const m = rand();
    faint.push(make(.32 + m * m * .55, .2 + .5 * rand() * rand() + .25 * m, x, y));
  }
  for (let k = 0, made = 0; k < nDust * 4 && made < nDust; k++) {
    const x = rand() * w, y = rand() * h;
    if (rand() > .04 + density(x, y) * 1.3) continue;
    faint.push(make(.26 + .12 * rand(), .12 + .3 * rand(), x, y)); made++;
  }
  const mid: Star[] = [];
  for (let k = 0; k < Math.round(area * o.mid); k++) { const m = rand(); mid.push(make(3 + m * m * 4, .4 + .5 * m)); }
  const bright: Star[] = [];
  const nBright = Math.max(1, Math.round(area * o.bright));
  for (let k = 0; k < nBright * 8 && bright.length < nBright; k++) {
    const s = make(20 + rand() * 18, .75 + .25 * rand());
    // Bright stars spread out, and off the name.
    if (o.clear?.(s.x, s.y) || s.y > h * .86 || s.y < h * .06 || s.x < 8 || s.x > w - 8) continue;
    if (bright.some(b => Math.hypot(b.x - s.x, b.y - s.y) < Math.min(w, h * 3) * .16)) continue;
    bright.push(s);
  }
  const clouds: Field['clouds'] = [];
  const tints = ['#3c46b0', '#6a40a8', '#1f6f86', '#45308c'];
  for (let k = 0; k < (o.clouds ?? 0); k++) {
    const rx = w * (.12 + .14 * rand());
    clouds.push({ x: rand() * w, y: h * (.15 + .7 * rand()), rx, ry: Math.min(h * (.3 + .3 * rand()), rx * .8), c: tints[k % tints.length]!, a: .05 + .05 * rand() });
  }
  return {
    key: `${o.key}:${w}x${h}@${box.dpr}:${box.dense}`, w, h, dpr: box.dpr, wrap: !!o.wrap, clouds,
    faint, mid, bright, band, tone, bw, bh, glow: o.band, tint: o.tint ?? 0,
  };
}

// The faint layer, painted once and cached.
function still(f: Field) {
  const W = Math.ceil(f.w * f.dpr), H = Math.ceil(f.h * f.dpr);
  return sprite('sky-field:' + f.key, W, H, (ctx) => {
    ctx.scale(f.dpr, f.dpr);
    // Night blue at the top, clear lower down: the sky reads as night over
    // any banner without hiding it. Part of the cached picture, so it's free.
    if (f.tint > 0) {
      const g = ctx.createLinearGradient(0, 0, 0, f.h), c = [6, 10, 30] as RGB;
      g.addColorStop(0, css(c, .5 * f.tint)); g.addColorStop(.55, css(c, .22 * f.tint)); g.addColorStop(1, css(c, 0));
      ctx.fillStyle = g; ctx.fillRect(0, 0, f.w, f.h);
    }
    for (const c of f.clouds) {
      for (const x of f.wrap ? [c.x - f.w, c.x, c.x + f.w] : [c.x]) {
        if (x + c.rx < 0 || x - c.rx > f.w) continue;
        ctx.save(); ctx.translate(x, c.y); ctx.scale(c.rx, c.ry);
        const g = ctx.createRadialGradient(0, 0, 0, 0, 0, 1), k = rgb(c.c);
        g.addColorStop(0, css(k, c.a)); g.addColorStop(.45, css(k, c.a * .5)); g.addColorStop(.75, css(k, c.a * .15)); g.addColorStop(1, css(k, 0));
        ctx.fillStyle = g; ctx.fillRect(-1, -1, 2, 2);
        ctx.restore();
      }
    }
    if (f.band && f.tone) {
      // Paint the band small and let smoothing make it a soft glow.
      const small = document.createElement('canvas');
      small.width = f.bw; small.height = f.bh;
      const sc = small.getContext('2d');
      if (sc) {
        const img = sc.createImageData(f.bw, f.bh);
        const cool = [92, 120, 255], mid = [160, 158, 255], warm = [255, 232, 206], rose = [255, 150, 205];
        for (let i = 0; i < f.band.length; i++) {
          const d = f.band[i]!, k = f.tone[i]!;
          // Blue-violet at the thin edges, cream where it's thick and warm
          // toward the bulge, a hint of rose here and there.
          const c1 = smooth(.05, .45, d), c2 = smooth(.35, .95, d * (.7 + .6 * k));
          let r = cool[0]! + (mid[0]! - cool[0]!) * c1, g = cool[1]! + (mid[1]! - cool[1]!) * c1, b = cool[2]! + (mid[2]! - cool[2]!) * c1;
          r += (warm[0]! - r) * c2; g += (warm[1]! - g) * c2; b += (warm[2]! - b) * c2;
          const p = smooth(.6, .95, k) * smooth(.1, .4, d) * .32;
          img.data[i * 4] = r + (rose[0]! - r) * p; img.data[i * 4 + 1] = g + (rose[1]! - g) * p; img.data[i * 4 + 2] = b + (rose[2]! - b) * p;
          img.data[i * 4 + 3] = clamp(Math.pow(d, 1.25) * f.glow * .36) * 255;
        }
        sc.putImageData(img, 0, 0);
        ctx.imageSmoothingEnabled = true; ctx.imageSmoothingQuality = 'high';
        const pad = f.w / f.bw;
        ctx.drawImage(small, 0, 0, f.bw, f.bh, -pad * .5, -pad * .5, f.w + pad, f.h + pad);
      }
    }
    ctx.globalCompositeOperation = 'lighter';
    for (const s of f.faint) {
      const copies = f.wrap ? [s.x, s.x - f.w, s.x + f.w] : [s.x];
      for (const x of copies) {
        if (x < -4 || x > f.w + 4) continue;
        if (s.size > .6) stamp(ctx, point(s.c), x, s.y, s.size * 7, s.a * .7);
        ctx.globalAlpha = s.a;
        ctx.fillStyle = s.c;
        ctx.beginPath(); ctx.arc(x, s.y, s.size, 0, TAU); ctx.fill();
      }
    }
    // Stars dim toward the bottom, as near a horizon.
    ctx.globalCompositeOperation = 'destination-out'; ctx.globalAlpha = 1;
    const g = ctx.createLinearGradient(0, f.h * .7, 0, f.h);
    g.addColorStop(0, 'rgba(0,0,0,0)'); g.addColorStop(1, 'rgba(0,0,0,.6)');
    ctx.fillStyle = g; ctx.fillRect(0, f.h * .7, f.w, f.h * .3);
  });
}
const low = (f: Field, y: number) => 1 - .6 * smooth(.7, 1, y / f.h);

/** Paint the field: faint layer, twinkling medium stars and bright stars.
 *  `shift` slides it left (CSS px) when it drifts. `bright` scales the whole sky. */
export function drawField(ctx: CanvasRenderingContext2D, f: Field, t: number, shift = 0, bright = 1) {
  ctx.globalCompositeOperation = f.tint > 0 ? 'source-over' : 'lighter';
  const img = still(f), iw = img.width - GAP, ih = img.height;
  ctx.globalAlpha = bright;
  const off = f.wrap ? ((shift % f.w) + f.w) % f.w : 0;
  ctx.drawImage(img, 0, 0, iw, ih, -off, 0, f.w, f.h);
  if (off > .01) ctx.drawImage(img, 0, 0, iw, ih, f.w - off, 0, f.w, f.h);
  ctx.globalCompositeOperation = 'lighter';
  const at = (x: number) => f.wrap ? ((x - off) % f.w + f.w) % f.w : x;
  // Drawn twice near the edges when the sky drifts, so stars slide off one
  // side and on at the other without popping.
  const twice = (x: number, r: number, paint: (x: number) => void) => {
    paint(x);
    if (f.wrap && x < r) paint(x + f.w);
    else if (f.wrap && x > f.w - r) paint(x - f.w);
  };
  // Medium stars shimmer: two speeds of smooth noise, so it never repeats.
  for (const s of f.mid) {
    const n = noise1(t * .9 * s.sp + s.ph) * .65 + noise1(t * 3.1 * s.sp + s.ph * 1.7) * .35;
    const a = s.a * (.62 + .38 * n) * bright * low(f, s.y), size = s.size * (.92 + .1 * n);
    twice(at(s.x), size / 2, x => stamp(ctx, point(s.c), x, s.y, size, a));
  }
  // Bright stars breathe more slowly, with a quick scintillating flutter.
  for (const s of f.bright) {
    const n = noise1(t * .45 * s.sp + s.ph) * .7 + noise1(t * 4.3 + s.ph * 3) * .3;
    const b = bright * low(f, s.y);
    twice(at(s.x), s.size / 2, x => {
      stamp(ctx, cross(s.c), x, s.y, s.size * (.88 + .14 * n), s.a * (.78 + .22 * n) * b);
      stamp(ctx, point(s.c), x, s.y, s.size * .38, .9 * b);
    });
  }
  ctx.globalAlpha = 1;
}
