// Petals: cherry blossom on a spring breeze. Notched sakura petals, pink at
// the tip and pale at the base, flutter down in 3D: they turn and tip,
// narrowing edge-on, shading as they turn from the light and brightening as
// they face it. The breeze curls their paths. Far petals are small and soft,
// a couple of close ones drift past large and out of focus, and now and then
// a gust sweeps through carrying a little swirl of petals with it.
import { sprite, type Box, type Fx } from './engine.ts';
import { clamp, count, lerp, noise1, noise3, smooth, TAU } from './kit.ts';
import { norm, orient, softenCanvas } from './_drift.ts';

const LEVELS = 7;
type Petal = {
  x: number; y: number; vx: number; vy: number;
  /** Length, CSS px. */
  size: number;
  /** 0 far .. 1 near. */
  z: number;
  spin: number; flip: number; roll: number;
  spinRate: number; flipRate: number; rollRate: number;
  /** Which blossom it's from (see TINTS). */
  tint: number;
  /** Rocking: most petals swing to and fro like a falling leaf; a few tumble over and over. */
  rock: number; rockRate: number; tumble: boolean;
  seed: number;
  /** Carried in by a gust: circles its swirl, and isn't replaced when it leaves. */
  gust?: { swirl: Gust; angle: number; reach: number; speed: number; lag: number };
};
/** A gust crossing from left to right over `long` seconds, from `at`, with a swirl of petals at its heart. */
type Gust = { at: number; long: number; height: number; weave: number; cx: number; cy: number; k: number };
type State = { petals: Petal[]; rand: () => number; scale: number; edge: number; gusts: Gust[]; next: number; seed: number };

// The light comes from the upper left, a little in front.
const LIGHT = norm([-.45, -.7, .55]);
const HALF = norm([LIGHT[0], LIGHT[1], LIGHT[2] + 1]);

/** The outline of a sakura petal, tip up, notched at the tip, narrowing to the base. `s` is its length. */
function outline(ctx: CanvasRenderingContext2D, s: number) {
  const k = s / 1.24;
  ctx.beginPath();
  ctx.moveTo(0, .62 * k);
  ctx.bezierCurveTo(.2 * k, .5 * k, .5 * k, .12 * k, .49 * k, -.22 * k);
  ctx.bezierCurveTo(.48 * k, -.48 * k, .33 * k, -.62 * k, .17 * k, -.61 * k);
  ctx.quadraticCurveTo(.06 * k, -.6 * k, 0, -.47 * k);
  ctx.quadraticCurveTo(-.06 * k, -.6 * k, -.17 * k, -.61 * k);
  ctx.bezierCurveTo(-.33 * k, -.62 * k, -.48 * k, -.48 * k, -.49 * k, -.22 * k);
  ctx.bezierCurveTo(-.5 * k, .12 * k, -.2 * k, .5 * k, 0, .62 * k);
  ctx.closePath();
}

// Two blossoms: a blush pink, and a paler one that's nearly white.
const TINTS = [
  ['rgb(240,150,182)', 'rgb(246,176,200)', 'rgb(252,214,226)', 'rgb(255,240,240)', 'rgb(250,244,226)'],
  ['rgb(246,182,204)', 'rgb(250,206,222)', 'rgb(254,232,238)', 'rgb(255,248,246)', 'rgb(252,248,232)'],
];

/** A strip of LEVELS petals, from turned away from the light to facing it.
 *  `blur` softens them for far or close, out-of-focus petals. */
function strip(res: number, blur: number, tint: number) {
  const pad = Math.ceil(2 + blur * 2.2), cell = res + pad * 2, ink = TINTS[tint]!;
  return sprite(`petal:${res}:${blur}:${tint}`, cell * LEVELS, cell, ctx => {
    for (let f = 0; f < LEVELS; f++) {
      const lit = f / (LEVELS - 1);
      ctx.save();
      ctx.translate(f * cell + cell / 2, cell / 2);
      const s = res * .96, k = s / 1.24;
      outline(ctx, s);
      ctx.save();
      ctx.clip();
      // Soft pink, deepest at the tip, fading to a pale, creamy base.
      const g = ctx.createLinearGradient(0, -.62 * k, 0, .62 * k);
      g.addColorStop(0, ink[0]!); g.addColorStop(.22, ink[1]!); g.addColorStop(.6, ink[2]!); g.addColorStop(.9, ink[3]!); g.addColorStop(1, ink[4]!);
      ctx.fillStyle = g; ctx.fillRect(-s, -s, s * 2, s * 2);
      // A glow of light through the middle of the petal.
      const glow = ctx.createRadialGradient(-.1 * k, -.05 * k, 0, -.1 * k, -.05 * k, .45 * k);
      glow.addColorStop(0, 'rgba(255,240,246,.45)'); glow.addColorStop(1, 'rgba(255,240,246,0)');
      ctx.fillStyle = glow; ctx.fillRect(-s, -s, s * 2, s * 2);
      // Fine veins fanning from the base.
      ctx.strokeStyle = 'rgba(214,112,150,.22)'; ctx.lineWidth = Math.max(.5, res * .018);
      for (const a of [-.5, -.25, 0, .25, .5]) {
        ctx.beginPath(); ctx.moveTo(0, .58 * k);
        ctx.quadraticCurveTo(a * .35 * k, .05 * k, a * .62 * k, -.5 * k + Math.abs(a) * .12 * k);
        ctx.stroke();
      }
      // Turned away it darkens to a deeper rose; facing the light it goes bright and pale.
      ctx.fillStyle = lit < .55 ? `rgba(120,46,86,${(.55 - lit) * 1.05})` : `rgba(255,246,250,${(lit - .55) * .95})`;
      ctx.fillRect(-s, -s, s * 2, s * 2);
      ctx.restore();
      // A slightly deeper rim.
      outline(ctx, s);
      ctx.strokeStyle = `rgba(222,120,160,${.35 - lit * .15})`; ctx.lineWidth = Math.max(.6, res * .025);
      ctx.stroke();
      ctx.restore();
    }
    if (blur) softenCanvas(ctx, cell * LEVELS, cell, blur);
  });
}

/** Where a petal's width (u), length (v) and face (n) point. */
function turn(p: Petal) {
  // The rock tips it to and fro, on top of a slow turn (or a tumble).
  const rock = Math.sin(p.rock), spin = p.spin + rock * .35;
  // Tumbling, it passes quickly through edge-on and lingers face-on, as a
  // cupped petal seems to. Rocking, it tips well over each way but comes back
  // to face us.
  const flip = p.tumble ? p.flip - .35 * Math.sin(2 * p.flip) : Math.sin(p.flip) * .45 + rock * .9;
  const roll = p.tumble ? p.roll : Math.sin(p.roll) * .4 + Math.sin(p.rock * .5 + p.seed) * .45;
  return orient(spin, flip, roll);
}

function make(rand: () => number, scale: number, z: number): Petal {
  return {
    x: 0, y: 0, vx: 0, vy: 0, z,
    size: (z > .9 ? 40 : 10 + z * 15) * (.85 + rand() * .3) * scale, tint: rand() < .35 ? 1 : 0,
    spin: rand() * TAU, flip: rand() * TAU, roll: rand() * TAU,
    spinRate: (rand() - .5) * 1.2, flipRate: (rand() < .5 ? -1 : 1) * (.8 + rand() * 1.6), rollRate: (rand() - .5) * .5,
    rock: rand() * TAU, rockRate: 1.5 + rand() * 1.3, tumble: z < .9 && rand() < .3,
    seed: rand() * 100,
  };
}

/** How deep a resident petal sits: mostly the middle distance, some far. */
const depthOf = (rand: () => number) => rand() < .35 ? .08 + rand() * .27 : .4 + rand() * .45;

/** The breeze at a point: a steady drift to the right that curls around
 *  slowly turning eddies (the curl of a noise field, so it never bunches up). */
function breeze(s: State, x: number, y: number, t: number) {
  const f = .0055 / s.scale, u = x * f, v = y * f, z = t * .07 + s.seed, e = .01;
  const du = (noise3(u + e, v, z) - noise3(u - e, v, z)) / (2 * e);
  const dv = (noise3(u, v + e, z) - noise3(u, v - e, z)) / (2 * e);
  const curl = 14 * s.scale;
  return [(16 + 6 * noise1(t * .05 + s.seed)) * s.scale + dv * curl, -du * curl] as const;
}

/** Where a gust's heart is, `k` of the way through it (0..1): it rushes in
 *  from off the left edge, lingers and turns over the middle, then rushes off
 *  to the right, weaving up and down. */
function heart(q: Gust, box: Box, k: number) {
  return [lerp(-.25, 1.25, k + .12 * Math.sin(k * TAU)) * box.w, (q.height + Math.sin(k * TAU * .8 + q.weave) * .14) * box.h] as const;
}
function gustAt(q: Gust, box: Box, t: number) {
  q.k = (t - q.at) / q.long;
  [q.cx, q.cy] = heart(q, box, q.k);
}

const petals: Fx<State> = {
  warm: 6,
  setup(box, rand) {
    const scale = clamp(.45 + .55 * box.h / 240, .62, 1.1);
    // Smaller boxes draw everything smaller, so they need more of it for the same look.
    const fill = 1 / (scale * scale);
    const petals: Petal[] = [];
    const n = count(box, 2.8 * fill, 12, 70), near = count(box, .11, 1, 3);
    for (let i = 0; i < n + near; i++) {
      const p = make(rand, scale, i < near ? .92 + rand() * .08 : depthOf(rand));
      p.x = rand() * box.w; p.y = rand() * (box.h + p.size * 2) - p.size;
      petals.push(p);
    }
    petals.sort((a, b) => a.z - b.z);
    return { petals, rand, scale, edge: 50 * scale, gusts: [], next: 1.5 + rand() * 8, seed: rand() * 50 };
  },
  update(s, box, t, dt) {
    const { w, h } = box, edge = s.edge;
    // Now and then a gust, with a little swirl of petals riding in on it.
    if (t >= s.next) {
      const q: Gust = { at: t, long: 4.5 + s.rand() * 2, height: .3 + s.rand() * .35, weave: s.rand() * TAU, cx: 0, cy: 0, k: 0 };
      s.gusts.push(q);
      gustAt(q, box, t);
      // Strung out along the gust's path, each a little behind the one before,
      // circling as they go: together they trace a loose spiral.
      const many = Math.round(count(box, .6, 5, 14));
      for (let i = 0; i < many; i++) {
        const p = make(s.rand, s.scale, .3 + s.rand() * .55), lag = i / many * .3 + s.rand() * .03;
        p.gust = { swirl: q, lag, angle: lag * 26 + s.rand() * .6, reach: (26 + s.rand() * 24) * s.scale, speed: 3.4 + s.rand() * .6 };
        p.x = -s.edge * 3; p.y = q.cy;
        s.petals.push(p);
      }
      s.next = t + 12 + s.rand() * 10;
    }
    for (const q of s.gusts) gustAt(q, box, t);
    s.gusts = s.gusts.filter(q => q.k < 1.6);

    for (let i = s.petals.length - 1; i >= 0; i--) {
      const p = s.petals[i]!, depth = .45 + p.z * .8;
      p.spin += p.spinRate * dt; p.flip += p.flipRate * (p.tumble ? 1 : .12) * dt; p.roll += p.rollRate * dt; p.rock += p.rockRate * dt;
      const o = turn(p);
      let [bx, by] = breeze(s, p.x, p.y, t);
      // Gusts push everything near their path, and stir the petals up.
      for (const q of s.gusts) {
        const near = Math.exp(-((p.y - q.cy) ** 2) / (2 * (h * .35) ** 2)) * Math.exp(-((p.x - q.cx) ** 2) / (2 * (w * .22) ** 2));
        const power = smooth(0, .15, q.k) * (1 - smooth(.85, 1.15, q.k));
        bx += near * power * 70 * s.scale; by -= near * power * 12 * s.scale;
        p.flip += near * power * p.flipRate * 1.5 * dt;
      }
      // Flat to the fall it floats; edge-on it drops faster. Tipped, it glides.
      const fall = 18 * (1.2 - .65 * Math.abs(o.ny)) * s.scale;
      const glide = 30 * o.nx * o.ny * s.scale;
      const tx = (bx + glide) * depth, ty = (fall + by) * depth;
      const ease = 1 - Math.exp(-dt * 2.5);
      p.vx += (tx - p.vx) * ease; p.vy += (ty - p.vy) * ease;
      const g = p.gust, q = g?.swirl;
      if (g && q && q.k - g.lag < 1) {
        // Riding the gust: circling where its heart was a moment ago, loosening as it dies away.
        const k = q.k - g.lag, hold = 1 - smooth(.65, 1, k);
        g.angle += g.speed * dt;
        const [cx, cy] = heart(q, box, k), r = g.reach * (1 + Math.max(0, k) * .6);
        const ox = cx + Math.cos(g.angle) * r * .8, oy = cy + Math.sin(g.angle) * r * .5;
        const pull = hold * (1 - Math.exp(-dt * 9));
        const nx = lerp(p.x + p.vx * dt, ox, pull), ny = lerp(p.y + p.vy * dt, oy, pull);
        // Keep its real speed, so it flies on smoothly when the gust lets go.
        if (dt > 0) { p.vx = lerp(p.vx, (nx - p.x) / dt, hold); p.vy = lerp(p.vy, (ny - p.y) / dt, hold); }
        p.x = nx; p.y = ny;
        // Seen going round: bigger in front, smaller behind.
        p.z = clamp(.58 + .27 * Math.sin(g.angle), .3, .85);
      } else {
        p.x += p.vx * dt; p.y += p.vy * dt;
      }
      if (g) {
        // A gust's petal leaves for good once it's been let go and is out of sight.
        const k = g.swirl.k - g.lag;
        if (k > .5 && (p.y - p.size > h + 4 || p.x - p.size > w + edge || p.x < -edge * 2 || k > 8)) s.petals.splice(i, 1);
        continue;
      }
      if (p.x > w + edge) p.x -= w + edge * 2;
      else if (p.x < -edge) p.x += w + edge * 2;
      if (p.y - p.size > h + 4) {
        // Back in above the top, somewhere new.
        const fresh = make(s.rand, s.scale, p.z > .9 ? .92 + s.rand() * .08 : depthOf(s.rand));
        fresh.x = s.rand() * (w + edge * 2) - edge; fresh.y = -fresh.size - s.rand() * 20 * s.scale;
        fresh.vx = p.vx; fresh.vy = fresh.size;
        s.petals[i] = fresh;
      }
    }
    s.petals.sort((a, b) => a.z - b.z);
  },
  draw(ctx, s, box) {
    const { dpr } = box;
    const res = Math.min(72, Math.ceil(22 * s.scale * dpr / 4) * 4);
    for (const p of s.petals) {
      const o = turn(p);
      const facing = Math.abs(o.nx * LIGHT[0] + o.ny * LIGHT[1] + o.nz * LIGHT[2]);
      const spec = Math.abs(o.nx * HALF[0] + o.ny * HALF[1] + o.nz * HALF[2]);
      const lit = clamp(.22 + .6 * facing + .25 * Math.pow(spec, 8));
      // Close petals are out of focus; far ones slightly soft and veiled by the air.
      const near = p.z > .9, far = p.z < .36;
      const r = near ? 32 : far ? Math.max(16, res >> 1) : res;
      const sheet = strip(r, near ? 3 : far ? 1 : 0, p.tint);
      // Petals riding a swirl grow and shrink as they come round towards us and away.
      const cell = sheet.height, unit = p.size / (r * .96) * (p.gust ? .75 + .55 * (p.z - .3) : 1);
      ctx.globalAlpha = near ? .78 : far ? .5 + p.z * 1.2 : 1;
      ctx.setTransform(dpr * unit * o.ux, dpr * unit * o.uy, dpr * unit * o.vx, dpr * unit * o.vy, dpr * p.x, dpr * p.y);
      ctx.drawImage(sheet, Math.round(lit * (LEVELS - 1)) * cell, 0, cell, cell, -cell / 2, -cell / 2, cell, cell);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.globalAlpha = 1;
  },
};
export default petals;
