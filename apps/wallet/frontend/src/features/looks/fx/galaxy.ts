// Galaxy: a spiral galaxy seen at a tilt, right of centre, turning slowly.
// A warm gold-white core blooms in the middle; two spiral arms wind out from
// it, glowing blue-white with young stars and dotted with pink nebulae, dark
// dust lanes running along their inner edges. Its stars orbit at their own
// pace (the inner ones faster) and flare up as they pass through the arms,
// so the arms hold their shape while the stars stream through them. Faint
// stars of our own galaxy lie scattered behind.
import { GAP, sprite, stamp, type Fx } from './engine.ts';
import { clamp, count, flare, glow, noise2, noise3, smooth, spark, TAU, type RGB } from './kit.ts';

const PITCH = 1 / Math.tan(24 * Math.PI / 180); // how tightly the arms wind
const SQUASH = .42;   // the tilt: how round the disk looks (1 face-on)
const ANGLE = -.3;    // the tilt's direction on screen
const PATTERN = .045; // the arms' turn, in radians a second
const CROSS = .55;    // where stars keep pace with the arms (out from the middle)

/** How much arm is here, 0..1, in the arms' own frame: two arms winding out. */
const armAt = (rho: number, phi: number, wobble = 0) =>
  Math.pow(.5 + .5 * Math.cos(2 * (phi - PITCH * Math.log(Math.max(rho, .02))) + wobble), 2.4);

// --- The glow of the disk ------------------------------------------------------
// Worked out once, pixel by pixel, and kept as plain numbers (which nothing can
// wipe); the texture is painted from them whenever it's needed.
const pixels = new Map<number, Uint8ClampedArray>();
function disk(res: number) {
  let px = pixels.get(res);
  if (!px) {
    px = new Uint8ClampedArray(res * res * 4);
    const half = res / 2;
    const bulge: RGB = [255, 204, 140], warm: RGB = [255, 222, 180], cool: RGB = [160, 182, 240], blue: RGB = [120, 170, 255];
    const crest: RGB = [215, 228, 255], pink: RGB = [255, 96, 160];
    for (let y = 0; y < res; y++) for (let x = 0; x < res; x++) {
      const dx = (x + .5 - half) / half * 1.08, dy = (y + .5 - half) / half * 1.08, rho = Math.hypot(dx, dy);
      if (rho > 1.08) continue;
      const phi = Math.atan2(dy, dx), wind = 2 * (phi - PITCH * Math.log(Math.max(rho, .02)));
      // Ragged, flocculent arms: the spiral is nudged by noise, and broken into clumps.
      const wob = 1.1 * noise3(dx * 3.1, dy * 3.1, 1.7) + .45 * noise3(dx * 8, dy * 8, 4.2);
      const arm = armAt(rho, phi, wob), clump = .6 + .4 * noise3(dx * 12, dy * 12, 8.5);
      const reach = smooth(.07, .27, rho) * (1 - smooth(.55, 1.02, rho));
      // Dust lanes along the inner edge of each arm, frayed into thin filaments.
      const lane = Math.pow(.5 + .5 * Math.cos(wind + wob + .95), 5);
      const thread = 1 - Math.abs(noise3(dx * 13, dy * 13, 2.2) + .3 * noise3(dx * 31, dy * 31, 5.5));
      const dust = lane * smooth(.07, .16, rho) * (1 - smooth(.5, .8, rho)) * smooth(.45, .9, thread);
      const dim = 1 - .62 * dust;
      const fall = Math.exp(-rho / .55);
      const lb = 1.2 * Math.exp(-Math.pow(rho / .07, 2)) + .6 * Math.exp(-rho / .085);
      const lw = .5 * Math.exp(-rho / .2) * dim, lk = .17 * Math.exp(-rho / .5) * (1 - smooth(.8, 1.05, rho)) * dim;
      const la = arm * clump * reach * fall * 1.35 * dim;
      const lc = Math.pow(arm, 4) * clump * clump * reach * fall * 1.3 * dim;
      const lp = Math.pow(arm, 3) * smooth(.84, .97, noise3(dx * 17, dy * 17, 6.1) * .5 + .5) * reach * .6 * dim;
      let r = 0, g = 0, b = 0;
      for (const [c, l] of [[bulge, lb], [warm, lw], [cool, lk], [blue, la], [crest, lc], [pink, lp]] as [RGB, number][]) { r += c[0] * l; g += c[1] * l; b += c[2] * l; }
      const peak = Math.max(r, g, b);
      if (peak < .5) continue;
      const a = Math.min(255, peak), i = (y * res + x) * 4;
      px[i] = r / peak * 255; px[i + 1] = g / peak * 255; px[i + 2] = b / peak * 255; px[i + 3] = a;
    }
    pixels.set(res, px);
  }
  const data = px;
  return sprite(`galaxy:disk:${res}`, res, res, c => {
    const img = c.createImageData(res, res);
    img.data.set(data);
    c.putImageData(img, 0, 0);
  });
}

/** The disk's glow again, small and blurry: drawn large, it blooms. */
function soft(res: number) {
  return sprite(`galaxy:soft:${res}`, 72, 72, (c, w) => {
    const big = disk(res), mid = document.createElement('canvas');
    mid.width = mid.height = 160;
    const m = mid.getContext('2d');
    if (!m) return;
    m.imageSmoothingQuality = 'high';
    m.drawImage(big, 0, 0, res, res, 0, 0, 160, 160);
    c.imageSmoothingQuality = 'high';
    c.drawImage(mid, 0, 0, w, w);
  });
}

type Star = { rho: number; phi: number; spin: number; m: number; kind: number; size: number };
type Knot = { rho: number; phi: number; size: number; m: number; ph: number };
type Far = { x: number; y: number; m: number; tw: number; ph: number; big: boolean };
type Glint = { x: number; y: number; size: number; ph: number };
type State = {
  gx: number; gy: number; G: number; res: number; stars: Star[]; knots: Knot[]; far: Far[]; wob: Float32Array; glints: Glint[];
  /** Reused each frame: stars sorted by colour and brightness, and the brightest. */
  buckets: number[][]; bright: number[];
};

// Star colours by kind: young blue-white, white, old gold.
const KINDS = ['200,220,255', '255,250,240', '255,214,160'];
const LEVELS = 6;
// The wobble of the arms, read off once on a coarse grid so the stars can
// follow the same ragged arms as the glow.
const GRID = 64;

const galaxy: Fx<State> = {
  warm: 6,
  fps: 60,
  setup(box, rand) {
    const { w, h, dpr } = box;
    // Big enough to fill the height at a tilt, right of centre.
    const G = Math.min(h * .95, w * .35);
    const gx = w - Math.max(w * .31, G * .97), gy = h * .5;
    const res = G * 2 * dpr > 640 ? 512 : G * 2 * dpr > 300 ? 384 : 256;
    const wob = new Float32Array(GRID * GRID);
    for (let j = 0; j < GRID; j++) for (let i = 0; i < GRID; i++) {
      const dx = (i / (GRID - 1) * 2 - 1) * 1.08, dy = (j / (GRID - 1) * 2 - 1) * 1.08;
      wob[j * GRID + i] = 1.1 * noise3(dx * 3.1, dy * 3.1, 1.7) + .45 * noise3(dx * 8, dy * 8, 4.2);
    }
    // Stars: an old warm crowd round the core, and a young disk that lights up in the arms.
    const stars: Star[] = [];
    const n = count(box, 42, 220, 900);
    for (let k = 0; k < n; k++) {
      const old = rand() < .3;
      const rho = old ? .02 + Math.pow(rand(), 1.8) * .45 : .08 + Math.pow(rand(), 1.1) * .85;
      const spin = PATTERN * CROSS / Math.max(rho, .12) * (.9 + .2 * rand());
      stars.push({ rho, phi: rand() * TAU, spin, m: .35 + .65 * rand(), kind: old ? 2 : rand() < .7 ? 0 : 1, size: rand() < .1 ? 1.7 : 1.15 });
    }
    // Pink nebulae, strung along the arms.
    const knots: Knot[] = [];
    for (let k = 0; k < Math.round(12 * box.dense + 3); k++) {
      const rho = .2 + rand() * .6, arm = rand() < .5 ? 0 : Math.PI;
      knots.push({ rho, phi: arm + PITCH * Math.log(rho) + (rand() - .5) * .3, size: .008 + rand() * .014, m: .4 + .6 * rand(), ph: rand() * TAU });
    }
    const far = Array.from({ length: count(box, 6, 18, 110) }, () => ({
      x: rand() * w, y: rand() * h, m: .15 + .6 * Math.pow(rand(), 2), tw: .4 + rand() * 1.4, ph: rand() * TAU, big: rand() < .12,
    }));
    // A few bright stars of our own galaxy, close by, with lens spikes.
    const glints: Glint[] = [];
    for (let k = 0; k < 3 && glints.length < 2; k++) {
      const x = w * (.4 + rand() * .58), y = h * (.1 + rand() * .8);
      // Not over the galaxy's bright middle.
      if (Math.hypot((x - gx) / G, (y - gy) / (G * .5)) < .5) continue;
      glints.push({ x, y, size: Math.min(26, h * .1) * (.75 + rand() * .4), ph: rand() * TAU });
    }
    return { gx, gy, G, res, stars, knots, far, wob, glints, buckets: Array.from({ length: KINDS.length * LEVELS }, () => []), bright: [] };
  },
  draw(ctx, s, _box, t) {
    const { gx, gy, G } = s;
    const ca = Math.cos(ANGLE), sa = Math.sin(ANGLE), turn = t * PATTERN;

    // Darker space round the galaxy, so it reads over a photo too.
    ctx.save();
    ctx.translate(gx, gy); ctx.rotate(ANGLE); ctx.scale(1, SQUASH * 1.25);
    stamp(ctx, glow('#000000', 0), 0, 0, G * 2.8, .5);
    ctx.restore();

    // Faint stars far behind.
    ctx.globalCompositeOperation = 'lighter';
    for (const f of s.far) {
      const a = f.m * (.7 + .3 * Math.sin(t * f.tw + f.ph));
      if (f.big) stamp(ctx, spark('#cfdcff', 32), f.x, f.y, 7, a);
      else { ctx.globalAlpha = a; ctx.fillStyle = '#dfe6ff'; ctx.fillRect(f.x - .5, f.y - .5, 1, 1); }
    }

    // A faint halo of light round the whole disk.
    ctx.save();
    ctx.translate(gx, gy); ctx.rotate(ANGLE); ctx.scale(1, SQUASH);
    stamp(ctx, glow('#6f7fd8', .05), 0, 0, G * 2.5, .16);
    // The disk's glow, turning with the arms.
    ctx.rotate(turn);
    const tex = disk(s.res), blur = soft(s.res);
    ctx.globalAlpha = .55;
    ctx.drawImage(blur, 0, 0, blur.width - GAP, blur.height, -G * 1.2, -G * 1.2, G * 2.4, G * 2.4);
    ctx.globalAlpha = 1;
    ctx.drawImage(tex, 0, 0, s.res, s.res, -G * 1.08, -G * 1.08, G * 2.16, G * 2.16);
    // Pink nebulae in the arms, glowing softly.
    const pink = glow('#ff5aa5', .2, 32);
    for (const k of s.knots) {
      const a = k.m * (.75 + .25 * Math.sin(t * .6 + k.ph));
      stamp(ctx, pink, Math.cos(k.phi) * k.rho * G, Math.sin(k.phi) * k.rho * G, k.size * G * 3, a * .4);
      stamp(ctx, glow('#ffd0e6', .3, 32), Math.cos(k.phi) * k.rho * G, Math.sin(k.phi) * k.rho * G, k.size * G * .8, a * .6);
    }
    ctx.restore();

    // The stars: each orbits at its own pace and brightens as it crosses an
    // arm. Sorted into a few colours and brightnesses, then drawn in batches.
    const { buckets, bright } = s;
    for (const list of buckets) list.length = 0;
    bright.length = 0;
    for (const st of s.stars) {
      const phi = st.phi + st.spin * t;
      // Where it sits against the arms, which turn more slowly.
      const ar = phi - turn, cx = Math.cos(phi) * st.rho, cy = Math.sin(phi) * st.rho;
      const gi = clamp(Math.round((Math.cos(ar) * st.rho / 1.08 + 1) / 2 * (GRID - 1)), 0, GRID - 1);
      const gj = clamp(Math.round((Math.sin(ar) * st.rho / 1.08 + 1) / 2 * (GRID - 1)), 0, GRID - 1);
      const arm = armAt(st.rho, ar, s.wob[gj * GRID + gi]!);
      const lit = st.kind === 2 ? .55 + .2 * arm : .1 + .9 * arm;
      const v = st.m * lit * (1 - smooth(.85, 1.05, st.rho));
      if (v < .06) continue;
      const X = gx + G * (cx * ca - cy * SQUASH * sa), Y = gy + G * (cx * sa + cy * SQUASH * ca);
      if (st.kind === 0 && v > .72 && st.size > 1.5) bright.push(X, Y, v);
      buckets[st.kind * LEVELS + Math.min(LEVELS - 1, Math.floor(v * LEVELS))]!.push(X, Y, st.size);
    }
    ctx.globalAlpha = 1;
    for (let b = 0; b < buckets.length; b++) {
      const list = buckets[b]!;
      if (!list.length) continue;
      const kind = Math.floor(b / LEVELS), level = (b % LEVELS + .7) / LEVELS;
      ctx.fillStyle = `rgba(${KINDS[kind]},${(level * .85).toFixed(3)})`;
      for (let i = 0; i < list.length; i += 3) { const z = list[i + 2]!; ctx.fillRect(list[i]! - z / 2, list[i + 1]! - z / 2, z, z); }
    }
    // The brightest young stars glint.
    const glint = spark('#a9c6ff', 32);
    for (let i = 0; i < bright.length; i += 3) stamp(ctx, glint, bright[i]!, bright[i + 1]!, 9, bright[i + 2]! * .7);

    for (const g of s.glints) stamp(ctx, flare('#cfdcff', 4), g.x, g.y, g.size, .55 + .2 * Math.sin(t * .5 + g.ph));

    // The core: a warm gold-white bloom, a little rounder than the disk (it's a bulge).
    ctx.save();
    ctx.translate(gx, gy); ctx.rotate(ANGLE); ctx.scale(1, .62);
    const breathe = 1 + .05 * noise2(t * .3, 1.3);
    stamp(ctx, glow('#ff9e48', .05), 0, 0, G * 1.1, .22 * breathe);
    stamp(ctx, glow('#ffbf6e', .1), 0, 0, G * .6, .5 * breathe);
    stamp(ctx, glow('#ffe7c2', .2), 0, 0, G * .22, .75);
    stamp(ctx, glow('#ffffff', .3), 0, 0, G * .06, 1);
    ctx.restore();
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
  },
};
export default galaxy;
