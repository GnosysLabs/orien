// Confetti: a slow shower of foil confetti after a celebration. Squares,
// a few discs and curling ribbons tumble in 3D as they fall: each piece turns
// end over end, narrowing to a sliver edge-on and widening as it faces us,
// darker as it turns from the light and brighter as it turns to it, with a
// little flash of foil at the moment it catches the light square on. Air drag
// keeps them falling slowly; tipped pieces glide sideways, so they sway and
// swoop. Far pieces are small and soft, a couple of close ones big and out of
// focus.
import { GAP, sprite, type Fx } from './engine.ts';
import { clamp, count, lerp, noise1, smooth, TAU, type RGB } from './kit.ts';
import { norm, orient, softenCanvas } from './_drift.ts';

// Gold foil, rose, pearl, mint, lilac: each as its shadow, body and highlight.
const INKS: { name: string; dark: RGB; body: RGB; light: RGB; foil: number }[] = [
  { name: 'gold', dark: [132, 88, 26], body: [226, 176, 70], light: [255, 244, 200], foil: 1 },
  { name: 'rose', dark: [150, 64, 92], body: [240, 146, 170], light: [255, 228, 236], foil: .6 },
  { name: 'pearl', dark: [138, 130, 152], body: [234, 228, 240], light: [255, 255, 255], foil: .7 },
  { name: 'mint', dark: [52, 130, 110], body: [144, 226, 198], light: [234, 255, 248], foil: .5 },
  { name: 'lilac', dark: [102, 80, 164], body: [186, 162, 240], light: [244, 236, 255], foil: .6 },
];
// Gold turns up most, as foil confetti does.
const WEIGHTS = [.3, .2, .18, .16, .16];
const LEVELS = 8;
const RECT = 0, DISC = 1, RIBBON = 2;

type Piece = {
  shape: number; ink: number;
  x: number; y: number; vx: number; vy: number;
  /** Size, CSS px (the long side). */
  size: number;
  /** 0 far .. 1 near. */
  z: number;
  /** How it's turned: spin in the picture, flip end over end, and a slower roll. */
  spin: number; flip: number; roll: number;
  spinRate: number; flipRate: number; rollRate: number;
  seed: number;
};
/** A fleck of glitter: too small to see turning, it shows as a twinkle when it catches the light. */
type Fleck = { x: number; y: number; fall: number; size: number; seed: number; rate: number; gold: boolean };
type State = { pieces: Piece[]; flecks: Fleck[]; rand: () => number; scale: number; edge: number };

// The light comes from the upper left, a little in front.
const LIGHT = norm([-.45, -.7, .55]);
const HALF = norm([LIGHT[0], LIGHT[1], LIGHT[2] + 1]);

/** The colour of foil at lighting `k` (0 in shadow, 1 facing the light). */
function shade(ink: typeof INKS[number], k: number): RGB {
  return k < .62 ? mixRGB(ink.dark, ink.body, k / .62) : mixRGB(ink.body, ink.light, (k - .62) / .38);
}
const mixRGB = (a: RGB, b: RGB, k: number): RGB => [lerp(a[0], b[0], k), lerp(a[1], b[1], k), lerp(a[2], b[2], k)];
const rgba = (c: RGB, a = 1) => `rgba(${c[0] | 0},${c[1] | 0},${c[2] | 0},${a})`;

// Each shape is painted once per colour as a strip of LEVELS frames, from in
// shadow to full in the light, so a piece just picks its frame as it turns.
// Sizes are in sprite units at res 32; `res` scales them for the screen.
const CELL: Record<number, [number, number]> = { [RECT]: [20, 32], [DISC]: [24, 24] };
function strip(shape: number, ink: number, soft: boolean, res: number) {
  const [cw, ch] = CELL[shape]!, k = res / 32, pad = Math.ceil((soft ? 7 : 2) * k);
  const fw = Math.ceil(cw * k) + pad * 2, fh = Math.ceil(ch * k) + pad * 2;
  return sprite(`confetti:${shape}:${ink}:${soft ? 1 : 0}:${res}`, fw * LEVELS, fh, ctx => {
    const c = INKS[ink]!, pw = cw * k, ph = ch * k;
    for (let f = 0; f < LEVELS; f++) {
      ctx.save();
      ctx.translate(f * fw + fw / 2, fh / 2);
      const lit = f / (LEVELS - 1), body = shade(c, lit);
      // Foil: a soft diagonal sheen across the face, stronger on gold.
      const g = ctx.createLinearGradient(-pw / 2, -ph / 2, pw / 2, ph / 2);
      const glossy = mixRGB(body, c.light, .4 * c.foil * (.4 + lit * .6)), dull = mixRGB(body, c.dark, .25 * c.foil);
      // Pearl shimmers pink at one end and blue at the other.
      const a = c.name === 'pearl' ? mixRGB(dull, [255, 196, 222], .35) : dull, b = c.name === 'pearl' ? mixRGB(dull, [186, 214, 255], .4) : dull;
      g.addColorStop(0, rgba(a)); g.addColorStop(.36, rgba(body)); g.addColorStop(.5, rgba(glossy));
      g.addColorStop(.64, rgba(body)); g.addColorStop(1, rgba(b));
      ctx.fillStyle = g;
      ctx.beginPath();
      if (shape === DISC) ctx.arc(0, 0, pw / 2, 0, TAU);
      else roundRect(ctx, -pw / 2, -ph / 2, pw, ph, Math.min(pw, ph) * .08);
      ctx.fill();
      // A bright edge where the foil's rim catches the light.
      ctx.strokeStyle = rgba(c.light, .2 + .35 * lit); ctx.lineWidth = Math.max(.6, k * .9);
      ctx.stroke();
      ctx.restore();
    }
    if (soft) softenCanvas(ctx, fw * LEVELS, fh, 2.4 * k);
  });
}

function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  ctx.moveTo(x + r, y); ctx.arcTo(x + w, y, x + w, y + h, r); ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r); ctx.arcTo(x, y, x + w, y, r); ctx.closePath();
}

/** Each colour's foil at 24 steps of light, as fill styles, made once. */
const TONES = INKS.map(c => Array.from({ length: 24 }, (_, i) => rgba(shade(c, i / 23))));

/** A curling ribbon of foil, `len` long, twisting along its length as it
 *  falls: drawn as a run of short bands, each shaded by how it faces. */
function ribbon(ctx: CanvasRenderingContext2D, ink: number, twist: number, curl: number, len: number) {
  const steps = 30, wide = len * .085, tones = TONES[ink]!;
  let px = 0, py = -len / 2, ph = 0;
  for (let i = 0; i <= steps; i++) {
    const a = i / steps;
    // The centre line curls in a lazy S; the ribbon turns about it.
    const x = Math.sin(a * 4.6 + curl) * len * .16, y = -len / 2 + a * len;
    const turn = a * 7.5 + twist, face = Math.cos(turn), half = wide * (.12 + .88 * Math.abs(face));
    if (i > 0) {
      const lit = clamp(.2 + .6 * Math.abs(face) + .35 * Math.pow(Math.max(0, Math.sin(turn + .9)), 6));
      ctx.fillStyle = tones[Math.round(lit * 23)]!;
      ctx.beginPath();
      ctx.moveTo(px - ph, py); ctx.lineTo(px + ph, py); ctx.lineTo(x + half, y + .5); ctx.lineTo(x - half, y + .5);
      ctx.closePath(); ctx.fill();
    }
    px = x; py = y; ph = half;
  }
}

/** A tiny four-point glint, for the flash of foil facing the light. */
function glint(res: number, tint = '255,240,210') {
  return sprite(`confetti-glint:${res}:${tint}`, res, res, (ctx, w) => {
    const r = w / 2;
    let g = ctx.createRadialGradient(r, r, 0, r, r, r * .5);
    g.addColorStop(0, 'rgba(255,255,250,1)'); g.addColorStop(.25, `rgba(${tint},.6)`); g.addColorStop(1, `rgba(${tint},0)`);
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
    ctx.translate(r, r);
    for (let i = 0; i < 4; i++) {
      ctx.rotate(TAU / 4);
      g = ctx.createLinearGradient(0, 0, r, 0);
      g.addColorStop(0, 'rgba(255,255,255,.9)'); g.addColorStop(.35, `rgba(${tint},.35)`); g.addColorStop(1, `rgba(${tint},0)`);
      ctx.fillStyle = g;
      ctx.beginPath(); ctx.moveTo(0, -w * .025); ctx.lineTo(r, 0); ctx.lineTo(0, w * .025); ctx.closePath(); ctx.fill();
    }
  });
}

/** Where a piece's width, length and face point as it tumbles. */
function turn(p: Piece) {
  // A flat piece flicks through edge-on quickly and seems to hang face-on.
  return orient(p.spin, p.flip - .2 * Math.sin(2 * p.flip), p.roll);
}

function pickInk(rand: () => number) {
  let k = rand();
  for (let i = 0; i < WEIGHTS.length; i++) { k -= WEIGHTS[i]!; if (k <= 0) return i; }
  return 0;
}

function make(rand: () => number, scale: number, w: number, h: number, fresh: boolean): Piece {
  const shapeRoll = rand(), shape = shapeRoll < .14 ? RIBBON : shapeRoll < .3 ? DISC : RECT;
  // Most in the middle distance; some far; one or two close. Ribbons stay in
  // the middle: too big up close, too fine far away.
  const roll = shape === RIBBON ? .5 : rand(), z = roll < .25 ? .1 + rand() * .25 : roll < .94 ? .38 + rand() * .47 : .9 + rand() * .1;
  const size = (shape === RIBBON ? 42 : shape === DISC ? 12 : 20) * (z > .88 ? 2.3 : .5 + z) * (.85 + rand() * .3) * scale;
  const p: Piece = {
    shape, ink: pickInk(rand), x: rand() * w, y: 0, vx: 0, vy: 0, size, z,
    spin: rand() * TAU, flip: rand() * TAU, roll: rand() * TAU,
    spinRate: (rand() - .5) * 1.6, flipRate: (rand() < .5 ? -1 : 1) * (2.2 + rand() * 3.2), rollRate: (rand() - .5) * 1.4,
    seed: rand() * 100,
  };
  if (shape === RIBBON) p.flipRate *= .35;
  p.y = fresh ? rand() * (h + size * 2) - size : -size - rand() * h * .25;
  return p;
}

const confetti: Fx<State> = {
  warm: 5,
  setup(box, rand) {
    const scale = clamp(.45 + .55 * box.h / 240, .62, 1.1);
    // Smaller boxes draw everything smaller, so they need more of it for the same look.
    const fill = 1 / (scale * scale);
    const pieces = Array.from({ length: count(box, 4 * fill, 16, 90) }, () => make(rand, scale, box.w, box.h, true));
    pieces.sort((a, b) => a.z - b.z);
    const flecks = Array.from({ length: count(box, 1 * fill, 6, 30) }, () => ({
      x: rand() * box.w, y: rand() * box.h, fall: (8 + rand() * 10) * scale, size: (6 + rand() * 7) * scale,
      seed: rand() * 100, rate: 1.5 + rand() * 2.5, gold: rand() < .6,
    }));
    return { pieces, flecks, rand, scale, edge: 40 * scale };
  },
  update(s, box, t, dt) {
    const { w, h } = box;
    const breeze = (6 + 10 * noise1(t * .07 + 3)) * s.scale;
    for (let i = 0; i < s.pieces.length; i++) {
      const p = s.pieces[i]!;
      // Tumbling, with the pace wandering a little.
      const pace = .8 + .4 * noise1(p.seed + t * .2);
      p.spin += p.spinRate * pace * dt;
      p.flip += p.flipRate * pace * dt;
      p.roll += p.rollRate * dt;
      // Flat to the fall it drifts slowly; edge-on it drops faster. Tipped,
      // it glides sideways. Closer pieces cross the screen faster.
      const o = turn(p), depth = .4 + p.z * .9;
      const fall = (p.shape === RIBBON ? 22 : 30) * (1.15 - .6 * Math.abs(o.ny)) * depth * s.scale;
      const glide = 55 * o.nx * o.ny * depth * s.scale * (p.shape === RIBBON ? .3 : 1);
      const ease = 1 - Math.exp(-dt * 3);
      p.vx += (breeze * depth + glide - p.vx) * ease;
      p.vy += (fall - p.vy) * ease;
      p.x += p.vx * dt; p.y += p.vy * dt;
      if (p.x > w + s.edge) p.x -= w + s.edge * 2;
      else if (p.x < -s.edge) p.x += w + s.edge * 2;
      if (p.y - p.size > h + 4) {
        // Gone below: a new piece comes in above the top.
        const fresh = make(s.rand, s.scale, w, h, false);
        fresh.x = s.rand() * (w + s.edge * 2) - s.edge;
        fresh.vy = fresh.size; fresh.vx = breeze;
        s.pieces[i] = fresh;
      }
    }
    // Keep far ones behind near ones.
    s.pieces.sort((a, b) => a.z - b.z);
    // Glitter drifts down slowly with the breeze; gone below, it comes back in at the top.
    for (const f of s.flecks) {
      f.y += f.fall * dt; f.x += breeze * .6 * dt;
      if (f.y > h + 8) { f.y = -8; f.x = s.rand() * w; }
      if (f.x > w + 8) f.x -= w + 16;
    }
  },
  draw(ctx, s, box, t) {
    const { dpr } = box;
    // Sharp pieces are painted to suit the screen; soft ones can be small, as
    // blur hides detail (and blurring is slow to paint).
    const res = Math.min(96, Math.round(32 * dpr * s.scale * 1.4 / 8) * 8);
    const flash = glint(48);
    for (const p of s.pieces) {
      const o = turn(p);
      // Far pieces sit back in the haze; the closest are veiled by being out of focus.
      const alpha = p.z < .3 ? .45 + p.z * 1.6 : p.z > .9 ? .85 : 1;
      if (p.shape === RIBBON) {
        // A ribbon turns slowly as a whole and twists along its length.
        const c = Math.cos(p.spin * .4), sn = Math.sin(p.spin * .4), sq = .7 + .3 * Math.abs(Math.cos(p.roll));
        ctx.setTransform(dpr * c * sq, dpr * sn * sq, -dpr * sn, dpr * c, dpr * p.x, dpr * p.y);
        ctx.globalAlpha = 1;
        ribbon(ctx, p.ink, p.flip, p.seed + p.roll, p.size);
        continue;
      }
      const facing = Math.abs(o.nx * LIGHT[0] + o.ny * LIGHT[1] + o.nz * LIGHT[2]);
      const spec = Math.abs(o.nx * HALF[0] + o.ny * HALF[1] + o.nz * HALF[2]);
      const lit = clamp(.2 + .6 * facing + .5 * Math.pow(spec, 10));
      // Close pieces are out of focus; far ones are small and painted small, which softens them too.
      const soft = p.z > .9, r = soft ? 28 : p.z < .25 ? Math.max(24, res >> 1) : res;
      const sheet = strip(p.shape, p.ink, soft, r);
      const fw = (sheet.width - GAP) / LEVELS, fh = sheet.height;
      // From sprite pixels to the piece's size on screen.
      const unit = p.size / (CELL[p.shape]![1] * r / 32);
      ctx.globalAlpha = alpha;
      ctx.setTransform(dpr * unit * o.ux, dpr * unit * o.uy, dpr * unit * o.vx, dpr * unit * o.vy, dpr * p.x, dpr * p.y);
      ctx.drawImage(sheet, Math.round(lit * (LEVELS - 1)) * fw, 0, fw, fh, -fw / 2, -fh / 2, fw, fh);
      // The flash as it squarely faces the light.
      // Far ones glint faintly; a close one is out of focus, so it just brightens.
      const glow = p.z > .9 ? 0 : smooth(.94, .997, spec) * (p.z < .3 ? .35 : 1) * (.55 + .45 * INKS[p.ink]!.foil);
      if (glow > .01) {
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        ctx.globalCompositeOperation = 'lighter';
        const g = Math.min(p.size * 2.6, 44 * s.scale);
        ctx.globalAlpha = glow;
        ctx.drawImage(flash, 0, 0, flash.width - GAP, flash.height, p.x - g / 2, p.y - g / 2, g, g);
        ctx.globalCompositeOperation = 'source-over';
      }
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    // Glitter: each fleck flashes now and then as it turns, then is gone again.
    ctx.globalCompositeOperation = 'lighter';
    const gold = glint(48, '255,214,140'), pearl = glint(48, '226,232,255');
    for (const f of s.flecks) {
      const k = Math.pow(Math.max(0, Math.sin(t * f.rate + f.seed)), 12) * (.5 + .5 * noise1(f.seed + t * .3));
      if (k < .02) continue;
      const image = f.gold ? gold : pearl, size = f.size * (.6 + .4 * k);
      ctx.globalAlpha = k;
      ctx.drawImage(image, 0, 0, 48, 48, f.x - size / 2, f.y - size / 2, size, size);
    }
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = 1;
  },
};
export default confetti;
