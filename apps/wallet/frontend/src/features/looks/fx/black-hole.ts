// Black hole: a black hole like the film Interstellar's, right of centre.
// A pure black shadow ringed by a hair-thin photon ring, and a blazing
// accretion disk seen nearly edge-on: white-hot at its inner edge, cooling
// through gold and orange to deep red, its turbulent streaks swirling round
// (the inner gas fastest). Gravity bends the light from the far side of the
// disk up over the top of the hole and under it, so the disk seems to wrap
// round it. The side spinning towards you is brighter and bluer, the side
// spinning away dimmer and redder. Stars behind drift slowly past, and are
// smeared into arcs as they slide behind it.
import { GAP, seeded, sprite, stamp, type Fx } from './engine.ts';
import { clamp, count, glow, lerp, noise1, noise3, smooth, TAU, type RGB } from './kit.ts';

// All sizes below are in units of the shadow's radius, R.

// The disk is drawn as two rings, each turning at its own speed: inner gas
// orbits faster than outer. They fade into each other, so no seam shows
// however far apart they drift. Speeds are in radians a second.
const RINGS = [
  { from: 1.5, to: 3.1, spin: .42 },
  { from: 2.3, to: 6, spin: .12 },
];
const EDGE = 1.55;   // inner edge of the disk
const OUTER = 6;     // outer edge of the disk
const TILT = .1;     // how open the disk looks (0 edge-on, 1 face-on)
const NEAR = 1.55;   // the near half of the disk is drawn this much deeper
const LENS = 1.6;    // radius of the ring where starlight bends most (Einstein ring)
const BENT = [.98, 2.2] as const; // the far side's light, bent round the shadow
const ARC_UP = 1.95, ARC_DOWN = 1.4, ARC_SIDE = 1.8; // how far it reaches above, below and to the sides
const ARC_REACH = 2.1; // and how far out it can glow at most
const BLOOM_PAD = .8; // margin round the glow

// Colour of the gas by distance out: white-hot, gold, orange, deep red.
const HEAT: [number, RGB][] = [[0, [255, 251, 242]], [.08, [255, 236, 196]], [.22, [255, 196, 112]], [.42, [252, 138, 58]],
  [.65, [215, 78, 32]], [.85, [150, 40, 18]], [1, [90, 20, 10]]];
function heat(rho: number): RGB {
  const k = clamp((rho - EDGE) / (OUTER - EDGE));
  for (let i = 1; i < HEAT.length; i++) {
    const [b, cb] = HEAT[i]!, [a, ca] = HEAT[i - 1]!;
    if (k <= b) { const f = (k - a) / (b - a); return [lerp(ca[0], cb[0], f), lerp(ca[1], cb[1], f), lerp(ca[2], cb[2], f)]; }
  }
  return HEAT[HEAT.length - 1]![1];
}
// How bright the gas is by distance out: blazing at the inner edge.
const shine = (rho: number) => rho < EDGE ? 0 : Math.pow(EDGE / rho, 1.5);
// How much of each ring shows at a distance: they hand over smoothly.
const share = (i: number, rho: number) => i === 0
  ? smooth(1.5, 1.6, rho) * (1 - smooth(2.35, 3.05, rho))
  : smooth(2.35, 3.05, rho) * (1 - smooth(4.2, 6, rho));
// How strongly the gas here is moving towards you (1) or away (-1): fastest,
// so most beamed, at the inner edge on either side.
const towards = (x: number, rho: number) => x / Math.max(rho, .001) * Math.sqrt(EDGE / Math.max(rho, EDGE));

// Texture sizes come in a few steps, so boxes of similar size share them.
const step = (px: number) => [128, 192, 256, 384, 512, 768].find(s => px <= s * 1.1) ?? 768;

// --- The gas ------------------------------------------------------------------
// Each ring's gas, unrolled: turbulent streaks stretched along the orbit and
// wound into a gentle spiral, a few hot clumps, fine filaments. Worked out
// once (plain numbers, so nothing can wipe it) and wrapped into a ring
// texture at whatever size is needed.
const AROUND = 1024, OUT = 160;
type Weave = { from: number; to: number; seed: number; wind: number; f: [number, number][]; clumps: number };
const gas = new Map<string, Float32Array>();
function unrolled(key: string, wv: Weave) {
  const found = gas.get(key);
  if (found) return found;
  const tab = new Float32Array(AROUND * OUT), rand = seeded(wv.seed);
  // [across, along] frequency of each layer of streaks: big, middling, fine.
  const [[r1, a1], [r2, a2], [r3, a3]] = wv.f as [[number, number], [number, number], [number, number]];
  const clumps = Array.from({ length: wv.clumps }, () => ({
    a: rand() * TAU, r: lerp(wv.from, wv.to, Math.pow(rand(), 1.4)), len: .25 + rand() * .7,
    w: (.04 + rand() * .1) * (wv.to - wv.from) / 3, k: .4 + rand() * .6,
  }));
  for (let j = 0; j < OUT; j++) {
    const rho = lerp(wv.from, wv.to, j / (OUT - 1)), wind = wv.wind * Math.log(rho);
    for (let n = 0; n < AROUND; n++) {
      const phi = n / AROUND * TAU, tw = phi + wind, c = Math.cos(tw), s = Math.sin(tw);
      let v = .52 + .5 * noise3(rho * r1 + wv.seed % 17, c * a1, s * a1) + .42 * noise3(rho * r2 + 3, c * a2, s * a2)
        + .26 * noise3(rho * r3 + 7, c * a3, s * a3);
      for (const k of clumps) {
        let da = Math.abs(phi - k.a) % TAU; if (da > Math.PI) da = TAU - da;
        const dr = (rho - k.r) / k.w, dd = da / k.len;
        if (dd < 2.5 && Math.abs(dr) < 2.5) v += k.k * Math.exp(-dr * dr - dd * dd);
      }
      tab[n * OUT + j] = clamp(v, 0, 1.6);
    }
  }
  gas.set(key, tab);
  return tab;
}

/** Wrap an unrolled table into a face-on ring, `S` pixels across, reaching
 *  out to `to`. `look(rho)` gives the colour and strength at a distance. */
function wrap(c: CanvasRenderingContext2D, S: number, tab: Float32Array, from: number, to: number, look: (rho: number) => [RGB, number]) {
  const img = c.createImageData(S, S), d = img.data, half = S / 2, k = to / half;
  const steps = Math.ceil(half) + 2, col: RGB[] = [], gain: number[] = [];
  for (let q = 0; q < steps; q++) { const [cc, g] = look(q * k); col.push(cc); gain.push(g); }
  for (let y = 0; y < S; y++) {
    const dy = (y + .5 - half) * k;
    for (let x = 0; x < S; x++) {
      const dx = (x + .5 - half) * k, rho = Math.sqrt(dx * dx + dy * dy);
      if (rho < from || rho > to) continue;
      const q = rho / k, g = gain[q | 0]!;
      if (g < .004) continue;
      const fj = (rho - from) / (to - from) * (OUT - 1), j = Math.min(OUT - 2, fj | 0), tj = fj - j;
      const fa = ((Math.atan2(dy, dx) / TAU + 1) % 1) * AROUND, n = fa | 0, ta = fa - n, n2 = (n + 1) % AROUND;
      const v = lerp(lerp(tab[n * OUT + j]!, tab[n * OUT + j + 1]!, tj), lerp(tab[n2 * OUT + j]!, tab[n2 * OUT + j + 1]!, tj), ta);
      // Dense streaks run hotter: whiter.
      const hot = clamp((v - .9) * 1.2), cc = col[q | 0]!, p = (y * S + x) * 4;
      d[p] = lerp(cc[0], 255, hot * .6); d[p + 1] = lerp(cc[1], 246, hot * .6); d[p + 2] = lerp(cc[2], 228, hot * .6);
      d[p + 3] = clamp(v * g) * 255;
    }
  }
  c.putImageData(img, 0, 0);
}

/** One ring of the disk, face-on, coloured by heat. */
function ring(i: number, res: number) {
  return sprite(`black-hole:ring:${i}:${res}`, res, res, (c, S) => {
    const L = RINGS[i]!;
    const tab = unrolled('ring' + i, { from: L.from, to: L.to, seed: 0xd15c + i * 131, wind: 1.3, f: [[3.2, 1.6], [11, 3.4], [34, 6]], clumps: 10 + i * 4 });
    wrap(c, S, tab, L.from, L.to, rho => [heat(rho), shine(rho) * share(i, rho) * .95]);
  });
}

/** The far side of the disk as gravity bends it round the shadow: the same
 *  gas, but seen face-on, so its streaks run long and fine round the arc. */
function bent(res: number) {
  return sprite(`black-hole:bent:${res}`, res, res, (c, S) => {
    const tab = unrolled('bent', { from: BENT[0], to: BENT[1], seed: 0xa2c, wind: .25, f: [[7, 1], [21, 1.9], [60, 3.2]], clumps: 12 });
    wrap(c, S, tab, BENT[0], BENT[1], rho => [heat(1.7 + Math.max(0, rho - 1) * 2.6), .62 * (1 - smooth(1.6, 2.2, rho))]);
  });
}

// --- Fixed overlays -----------------------------------------------------------
// Painted once per size, pixel by pixel. `fill(x, y)` gets the pixel's place
// in units of R from the hole's centre and returns [r, g, b, a] (0..255, 0..1).
function painted(key: string, W: number, H: number, unit: number, fill: (x: number, y: number) => [number, number, number, number], top = H / 2) {
  return sprite(key, W, H, (c, w, h) => {
    const img = c.createImageData(w, h), d = img.data;
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const [r, g, b, a] = fill((x + .5 - w / 2) / unit, (y + .5 - top) / unit);
      if (a <= 0) continue;
      const p = (y * w + x) * 4;
      d[p] = r; d[p + 1] = g; d[p + 2] = b; d[p + 3] = clamp(a) * 255;
    }
    c.putImageData(img, 0, 0);
  });
}

/** Doppler colour over the disk: bluer where the gas comes towards you,
 *  redder where it goes away. Drawn over the disk with 'source-atop'. */
const diskTint = (W: number, H: number, px: number) => painted(`black-hole:tint:${W}x${H}:${px}`, W, H, px, (x, y) => {
  const rho = Math.hypot(x, y / TILT), v = towards(x, rho);
  return v > 0 ? [190, 214, 255, .5 * Math.pow(v, 1.2)] : [255, 58, 16, .6 * Math.pow(-v, .8)];
});
/** Doppler brightness over the disk, which also thins the outer gas straight
 *  in front of and behind the hole, so the shadow stays black there. */
const diskBeam = (W: number, H: number, px: number) => painted(`black-hole:beam:${W}x${H}:${px}`, W, H, px, (x, y) => {
  const rho = Math.hypot(x, y / TILT), v = towards(x, rho), side = Math.abs(y / TILT) / Math.max(rho, .001);
  return [0, 0, 0, (.64 + .36 * v) * (1 - .88 * side * side * smooth(2, 3.8, rho))];
});

/** Where the bent light of the far side shows: a wide band over the top of
 *  the shadow, a thin one under it, thinnest at the sides. Brighter on the
 *  right, the side spinning towards you. */
const arcMask = (W: number, H: number, px: number, half: number) => painted(`black-hole:arc:${W}x${H}:${px}`, W, H, px, (x, y) => {
  const rho = Math.hypot(x, y);
  if (rho < .97) return [0, 0, 0, 0];
  const up = Math.max(0, -y / rho), down = Math.max(0, y / rho), v = towards(x, Math.max(rho, EDGE));
  const thick = .06 + .3 * Math.pow(up, 1.3) + .05 * Math.pow(down, 1.5), out = Math.max(0, rho - 1.03);
  const fall = Math.exp(-out / thick) * .8 + .2 * Math.exp(-out / (thick * 2.5));
  return [0, 0, 0, smooth(.985, 1.04, rho) * fall * (1 - smooth(half * .8, half, rho))
    * (up > 0 ? lerp(.85, 1.6, up) : lerp(.85, 1.2, down)) * (.7 + .45 * v)];
}, ARC_UP * px);

/** The photon ring: a hair-thin bright edge round the shadow with a soft glow
 *  outside it, brighter on the right. */
function photonRing(px: number) {
  const half = 1.45, n = Math.ceil(half * 2 * px), thin = Math.max(.012, .6 / px);
  return painted(`black-hole:photon:${n}`, n, n, n / 2 / half, (x, y) => {
    const rho = Math.hypot(x, y), off = rho - 1.005;
    const line = Math.exp(-(off * off) / (thin * thin));
    const halo = rho < 1 ? 0 : .28 * Math.exp(-(rho - 1) / .07) + .1 * Math.exp(-(rho - 1) / .3);
    const warm = clamp(1 - line);
    return [255, lerp(244, 190, warm), lerp(226, 120, warm), (line * .95 + halo) * (.78 + .32 * towards(x, EDGE))];
  });
}

// --- The effect ---------------------------------------------------------------
type Star = { x: number; y: number; m: number; tone: number; tw: number; ph: number };
type State = {
  cx: number; cy: number; R: number;
  disk: HTMLCanvasElement; arc: HTMLCanvasElement; bloom: HTMLCanvasElement; wide: HTMLCanvasElement;
  dw: number; dh: number; ah: number; phase: number[];
  stars: Star[]; x0: number; x1: number; drift: number;
  tintArc?: CanvasGradient;
};

const TONES = ['#ffffff', '#cfdcff', '#ffe6c8'];
/** A small soft star, white, blue-white or warm. */
const spark = (tone: number) => glow(TONES[tone]!, .12, 32);

const blackHole: Fx<State> = {
  warm: 6,
  setup(box, rand) {
    const { w, h, dpr } = box;
    // Sized to the box height, right of centre, clear of the avatar and name.
    const R = Math.min(h * .21, w * .085);
    const cx = w - Math.max(w * .3, R * 3.4), cy = h * .48;
    // The disk is drawn into its own canvas first, so it can be tinted for
    // the side spinning towards you and split into the half behind the hole
    // and the half in front of it.
    // Straight in front of and behind the hole the outer gas is too faint to
    // see, so the canvas needn't reach the disk's full depth.
    const dw = OUTER * 2 * R, dh = Math.ceil(R * .56) * 2;
    const disk = document.createElement('canvas');
    disk.width = Math.ceil(dw * dpr); disk.height = Math.ceil(dh * dpr / 2) * 2;
    // The bent light of the far side, wrapped round the shadow.
    const ah = ARC_SIDE * R;
    const arc = document.createElement('canvas');
    arc.width = Math.ceil(ah * 2 * dpr); arc.height = Math.ceil((ARC_UP + ARC_DOWN) * R * dpr);
    // Glow: the disk and arcs again, small and soft.
    const bloom = document.createElement('canvas');
    bloom.width = Math.ceil((dw + R * BLOOM_PAD * 2) / 4); bloom.height = Math.ceil(((ARC_UP + ARC_DOWN) * R + R * BLOOM_PAD * 2) / 4);
    const wide = document.createElement('canvas');
    wide.width = Math.ceil(bloom.width / 2); wide.height = Math.ceil(bloom.height / 2);
    // Stars behind: they drift slowly left, and wrap round well out of sight.
    const x0 = -cx - 40, x1 = w - cx + 40;
    const stars = Array.from({ length: count(box, 8, 26, 190) }, () => ({
      x: lerp(x0, x1, rand()), y: lerp(-cy - 20, h - cy + 20, rand()),
      m: .18 + .82 * Math.pow(rand(), 2.6), tone: Math.floor(rand() * 3), tw: .5 + rand() * 1.5, ph: rand() * TAU,
    }));
    return { cx, cy, R, disk, arc, bloom, wide, dw, dh, ah, phase: RINGS.map(() => rand() * TAU), stars, x0, x1, drift: -R * .11 };
  },
  draw(ctx, s, box, t) {
    const { dpr } = box, { cx, cy, R, dw, dh, ah } = s;
    const d = s.disk.getContext('2d'), a = s.arc.getContext('2d');
    if (!d || !a) return;
    const px = R * dpr, flick = 1 + .08 * noise1(t * .6);

    // Space round the hole, a little darker, so it reads over a photo too.
    ctx.save();
    ctx.translate(cx, cy); ctx.scale(1, .5);
    stamp(ctx, glow('#000000', .35), 0, 0, R * 15, .5);
    ctx.restore();

    // Stars behind, bent by the hole's gravity. Each star shows twice: once
    // pushed outward and stretched round the hole, and once, faint, on the
    // far side, squeezed close to the edge. Right behind it, both open into a
    // ring of light.
    ctx.globalCompositeOperation = 'lighter';
    const E = LENS * R, span = s.x1 - s.x0;
    for (const st of s.stars) {
      let x = (st.x - s.x0 + s.drift * t) % span;
      if (x < 0) x += span;
      x += s.x0;
      const y = st.y, b = Math.hypot(x, y) || .01, root = Math.sqrt(b * b + 4 * E * E), ux = x / b, uy = y / b;
      const m = st.m * (.82 + .18 * Math.sin(t * st.tw + st.ph)), size = 1.6 + 2.6 * st.m;
      for (let image = 0; image < 2; image++) {
        const theta = image ? (b - root) / 2 : (b + root) / 2;
        const r = Math.abs(theta);
        if (r < R * 1.02) continue;
        const q = E * E / (theta * theta);
        const along = Math.min(16, 1 / Math.abs(1 - q)), across = 1 / (1 + q);
        const alpha = m * (theta > 0 ? 1 : Math.min(1, along * across * .8));
        if (alpha < .02) continue;
        const X = ux * theta + cx, Y = uy * theta + cy;
        // Smeared along the circle round the hole: a curved streak of light,
        // brightest in the middle and fading out at its ends. It eases from a
        // dot into a streak, so nothing jumps.
        const sp = spark(st.tone), smear = smooth(1.35, 2.1, along);
        if (smear < 1) stamp(ctx, sp, X, Y, size * 2.2, alpha * (1 - smear));
        if (smear <= 0) continue;
        const half = Math.min(1.3, size * .5 * along / r), mid = Math.atan2(Y - cy, X - cx);
        const dot = size * 2.2 * Math.max(.5, across), n = Math.min(16, Math.max(3, Math.ceil(r * half * 2 / (dot * .3))));
        const overlap = dot / Math.max(.01, r * half * 2 / n), each = alpha * smear * 1.1 / Math.max(1, overlap * .6);
        for (let k = 0; k < n; k++) {
          const f = (k + .5) / n, ang = mid + half * (f * 2 - 1);
          stamp(ctx, sp, cx + Math.cos(ang) * r, cy + Math.sin(ang) * r, dot, each * Math.sin(f * Math.PI));
        }
      }
    }
    ctx.globalAlpha = 1;

    // A warm haze of light round the disk.
    ctx.save();
    ctx.translate(cx, cy); ctx.scale(1, .32);
    stamp(ctx, glow('#ff7a30', .1), 0, 0, R * 11, .16);
    ctx.restore();
    ctx.globalCompositeOperation = 'lighter';

    // The disk, turning: each ring at its own speed, seen nearly edge-on.
    const DW = s.disk.width, DH = s.disk.height;
    d.setTransform(1, 0, 0, 1, 0, 0);
    d.globalCompositeOperation = 'source-over'; d.globalAlpha = 1;
    d.clearRect(0, 0, DW, DH);
    d.globalCompositeOperation = 'lighter';
    for (let i = 0; i < RINGS.length; i++) {
      const L = RINGS[i]!, tex = ring(i, step(L.to * 2 * px));
      d.globalAlpha = i === 0 ? Math.min(1, flick) : 1;
      d.setTransform(dpr, 0, 0, dpr * TILT, DW / 2, DH / 2);
      d.rotate(s.phase[i]! + t * L.spin);
      d.drawImage(tex, 0, 0, tex.width - GAP, tex.height, -L.to * R, -L.to * R, L.to * 2 * R, L.to * 2 * R);
    }
    // Doppler: towards you (right) brighter and bluer, away (left) dimmer and redder.
    d.setTransform(1, 0, 0, 1, 0, 0);
    d.globalAlpha = 1;
    const tintImg = diskTint(DW, DH, px), beamImg = diskBeam(DW, DH, px);
    d.globalCompositeOperation = 'source-atop'; d.drawImage(tintImg, 0, 0, DW, DH, 0, 0, DW, DH);
    d.globalCompositeOperation = 'destination-in'; d.drawImage(beamImg, 0, 0, DW, DH, 0, 0, DW, DH);

    // The far side, bent up over the top of the hole and under it.
    const AW = s.arc.width, AH = s.arc.height, up = ARC_UP * R, down = ARC_DOWN * R;
    a.setTransform(1, 0, 0, 1, 0, 0);
    a.globalCompositeOperation = 'source-over'; a.globalAlpha = 1;
    a.clearRect(0, 0, AW, AH);
    const tex = bent(step(BENT[1] * 2 * px)), r = BENT[1] * R;
    a.globalAlpha = Math.min(1, flick);
    a.setTransform(dpr, 0, 0, dpr, AW / 2, up * dpr);
    a.rotate(s.phase[0]! + t * RINGS[0]!.spin * 1.15);
    a.drawImage(tex, 0, 0, tex.width - GAP, tex.height, -r, -r, r * 2, r * 2);
    a.setTransform(1, 0, 0, 1, 0, 0);
    a.globalAlpha = 1;
    const mask = arcMask(AW, AH, AW / 2 / ARC_SIDE, ARC_REACH);
    a.globalCompositeOperation = 'destination-in';
    a.drawImage(mask, 0, 0, AW, AH, 0, 0, AW, AH);
    a.setTransform(dpr, 0, 0, dpr, AW / 2, up * dpr);
    if (!s.tintArc) s.tintArc = tint(a, ah);
    a.globalCompositeOperation = 'source-atop';
    a.fillStyle = s.tintArc; a.fillRect(-ah, -up, ah * 2, up + down);

    // Glow first, so the shadow cuts it: the disk and arcs again, small and
    // spread wide.
    const b = s.bloom.getContext('2d'), wd = s.wide.getContext('2d');
    ctx.globalCompositeOperation = 'lighter';
    if (b && wd) {
      // The glow's canvas has a margin, so the blur fades out before its edge.
      const pad = R * BLOOM_PAD, bw = s.bloom.width, bh = s.bloom.height, k = bw / (dw + pad * 2);
      b.setTransform(1, 0, 0, 1, 0, 0);
      b.globalCompositeOperation = 'source-over'; b.clearRect(0, 0, bw, bh);
      b.imageSmoothingQuality = 'high';
      b.globalCompositeOperation = 'lighter';
      b.drawImage(s.disk, pad * k, (pad + up - dh / 2) * k, dw * k, dh * k);
      b.drawImage(s.arc, (pad + dw / 2 - ah) * k, pad * k, ah * 2 * k, (up + down) * k);
      wd.setTransform(1, 0, 0, 1, 0, 0);
      wd.globalCompositeOperation = 'source-over'; wd.clearRect(0, 0, s.wide.width, s.wide.height);
      wd.imageSmoothingQuality = 'high';
      wd.drawImage(s.bloom, 0, 0, s.wide.width, s.wide.height);
      const left = cx - dw / 2 - pad, top = cy - up - pad, W = dw + pad * 2, H = up + down + pad * 2;
      ctx.imageSmoothingQuality = 'high';
      ctx.globalAlpha = .7;
      ctx.drawImage(s.bloom, left, top, W, H);
      ctx.globalAlpha = .65;
      ctx.drawImage(s.wide, left, top, W, H);
    }

    // Then the far half of the disk, the bent light, the shadow, the photon
    // ring, and the near half of the disk crossing in front.
    const dx = cx - dw / 2, dy = cy - dh / 2;
    ctx.globalAlpha = 1;
    ctx.drawImage(s.disk, 0, 0, DW, DH / 2, dx, dy, dw, dh / 2);
    ctx.drawImage(s.arc, cx - ah, cy - up, ah * 2, up + down);
    ctx.globalCompositeOperation = 'source-over';
    ctx.fillStyle = '#000';
    ctx.beginPath(); ctx.arc(cx, cy, R, 0, TAU); ctx.fill();
    ctx.globalCompositeOperation = 'lighter';
    stamp(ctx, photonRing(px), cx, cy, R * 2.9, 1);
    ctx.globalAlpha = 1;
    // The near half looks deeper than the far half: closer, and bent towards you.
    ctx.drawImage(s.disk, 0, DH / 2, DW, DH / 2, dx, cy, dw, dh / 2 * NEAR);
    // Its inner edge blazes across the shadow, glowing over it.
    ctx.save();
    ctx.translate(cx, cy + R * EDGE * TILT * NEAR * .92); ctx.scale(1, .07);
    stamp(ctx, glow('#ffd8a0', .25), 0, 0, R * 3.3, .7 * flick);
    ctx.restore();
    // Where the gas rushes towards you it blazes blue-white.
    ctx.save();
    ctx.translate(cx + R * 1.85, cy); ctx.scale(1, .13);
    stamp(ctx, glow('#e6eeff', .15), 0, 0, R * 2.6, .32 * flick);
    ctx.restore();

    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
  },
};

/** Colour shift across the bent light: redder on the left, bluer on the right. */
function tint(c: CanvasRenderingContext2D, half: number) {
  const g = c.createLinearGradient(-half, 0, half, 0);
  g.addColorStop(0, 'rgba(255,60,25,.5)'); g.addColorStop(.3, 'rgba(255,95,45,.22)'); g.addColorStop(.5, 'rgba(255,150,80,0)');
  g.addColorStop(.7, 'rgba(200,225,255,.16)'); g.addColorStop(1, 'rgba(170,205,255,.42)');
  return g;
}

export default blackHole;
