// Autumn: maple, oak and birch leaves in crimson, amber, burnt orange and
// gold, drifting down through warm, hazy afternoon light. Each leaf has its
// veins and a deeper colour towards its edges, and shades as it turns from
// the light. Some spin and tumble as they fall; others seesaw down like a
// pendulum, gliding side to side and stalling at the end of each swing. Far
// leaves are small and veiled by the haze, a close one passes large and out
// of focus, and warm motes of light hang in the air.
import { sprite, type Fx } from './engine.ts';
import { clamp, count, hump, noise1, noise2, TAU } from './kit.ts';
import { norm, orient, softenCanvas } from './_drift.ts';

const LEVELS = 7;
const MAPLE = 0, OAK = 1, BIRCH = 2;
// Each kind of leaf: its shape, the colour near its stem, at its edges, and its veins.
const KINDS = [
  { shape: MAPLE, inner: '#ec6a34', outer: '#b01e24', rim: '#6f0f16', vein: 'rgba(255,190,120,.26)', weight: .2 },
  { shape: MAPLE, inner: '#f8c24c', outer: '#e2761c', rim: '#a4440f', vein: 'rgba(255,236,170,.3)', weight: .2 },
  { shape: MAPLE, inner: '#f29a36', outer: '#cf531a', rim: '#8a2e0e', vein: 'rgba(255,214,150,.28)', weight: .16 },
  { shape: MAPLE, inner: '#fbe068', outer: '#e0a822', rim: '#9a6a10', vein: 'rgba(255,248,200,.3)', weight: .12 },
  { shape: OAK, inner: '#d88a32', outer: '#9c4a18', rim: '#5e2a0c', vein: 'rgba(255,210,150,.22)', weight: .14 },
  { shape: OAK, inner: '#e9ab40', outer: '#bd6c1e', rim: '#7a4210', vein: 'rgba(255,230,170,.26)', weight: .08 },
  { shape: BIRCH, inner: '#fbe27a', outer: '#e4b42a', rim: '#a27a14', vein: 'rgba(255,250,210,.3)', weight: .1 },
];

type Leaf = {
  kind: number;
  x: number; y: number; vx: number; vy: number;
  /** Length, CSS px. */
  size: number;
  /** 0 far .. 1 near. */
  z: number;
  /** Seesaws down like a pendulum, rather than turning as it falls. */
  swing: boolean;
  /** Turning leaves: most rock and spin; some tumble right over. */
  tumble: boolean;
  /** For swinging leaves: where in the swing, how fast, and how wide. */
  phase: number; rate: number; reach: number;
  spin: number; flip: number; roll: number;
  spinRate: number; flipRate: number; rollRate: number;
  seed: number;
};
/** A mote of light: it glows up, hangs drifting for a while, and fades, then appears somewhere else. */
type Mote = { x: number; y: number; size: number; seed: number; life: number; span: number };
type State = { leaves: Leaf[]; motes: Mote[]; rand: () => number; scale: number; edge: number; seed: number };

// The sun is up and to the right, a little in front.
const LIGHT = norm([.5, -.65, .55]);

// --- Leaf shapes ----------------------------------------------------------------
// Drawn tip up in a box about 1 unit tall, the stem joining at (0, .28).

// The right half of a maple leaf, from the top tip round to the stem: five
// pointed lobes with toothed edges.
const MAPLE_HALF: [number, number][] = [
  [0, -.6], [.05, -.5], [.11, -.53], [.105, -.42], [.17, -.44], [.155, -.3],
  [.165, -.17], [.25, -.22], [.3, -.33], [.34, -.27], [.48, -.38], [.45, -.25], [.55, -.21], [.46, -.12], [.51, -.04], [.37, -.01],
  [.27, .07], [.36, .1], [.45, .19], [.33, .2], [.27, .26], [.1, .26], [0, .28],
];
// Where the maple's main veins run to: its lobe tips.
const MAPLE_TIPS: [number, number][] = [[0, -.6], [.48, -.38], [-.48, -.38], [.45, .19], [-.45, .19]];

function mapleOutline(ctx: CanvasRenderingContext2D, k: number) {
  ctx.beginPath();
  for (const [x, y] of MAPLE_HALF) ctx.lineTo(x * k, y * k);
  for (let i = MAPLE_HALF.length - 2; i > 0; i--) { const [x, y] = MAPLE_HALF[i]!; ctx.lineTo(-x * k, y * k); }
  ctx.closePath();
}

// An oak leaf: long, with rounded lobes down each side.
const OAK_LOBES = [[-.41, .16], [-.24, .27], [-.04, .31], [.15, .25], [.31, .15]] as const;
function oakOutline(ctx: CanvasRenderingContext2D, k: number) {
  ctx.beginPath();
  ctx.moveTo(0, -.58 * k);
  for (const side of [1, -1]) {
    const lobes = side > 0 ? OAK_LOBES : [...OAK_LOBES].reverse();
    if (side < 0) ctx.lineTo(-.03 * k, .4 * k);
    for (let i = 0; i < lobes.length; i++) {
      const [y, wide] = lobes[i]!, x = wide * side;
      // Round out to the lobe, then in to the notch beside it.
      const dy = side > 0 ? 1 : -1, ny = y + .1 * dy;
      ctx.quadraticCurveTo(x * 1.12 * k, (y - .1 * dy) * k, x * k, y * k);
      ctx.quadraticCurveTo(x * 1.06 * k, (y + .07 * dy) * k, x * .3 * k, ny * k);
    }
    if (side > 0) ctx.quadraticCurveTo(.1 * k, .38 * k, .03 * k, .4 * k);
    else ctx.quadraticCurveTo(-.08 * k, -.56 * k, 0, -.58 * k);
  }
  ctx.closePath();
}

// A birch leaf: a pointed oval with a finely toothed edge.
function birchOutline(ctx: CanvasRenderingContext2D, k: number) {
  ctx.beginPath();
  const n = 22;
  for (const side of [1, -1]) {
    for (let i = 0; i <= n; i++) {
      const a = side > 0 ? i / n : 1 - i / n, y = -.56 + a * .84;
      // Widest a little below the middle; a tooth every other point.
      const wide = .3 * Math.pow(Math.sin(Math.PI * Math.pow(a, .85)), .9) * (i % 2 ? 1 : .93);
      ctx.lineTo(wide * side * k, y * k);
    }
  }
  ctx.closePath();
}

function outline(ctx: CanvasRenderingContext2D, shape: number, k: number) {
  if (shape === MAPLE) mapleOutline(ctx, k); else if (shape === OAK) oakOutline(ctx, k); else birchOutline(ctx, k);
}

function veins(ctx: CanvasRenderingContext2D, shape: number, k: number, ink: string, width: number) {
  ctx.strokeStyle = ink; ctx.lineCap = 'round';
  const from = shape === MAPLE ? .28 : shape === OAK ? .4 : .28;
  const tips: [number, number][] = shape === MAPLE ? MAPLE_TIPS
    : shape === OAK ? OAK_LOBES.flatMap(([y, wide]) => [[wide * .85, y], [-wide * .85, y]] as [number, number][])
    : [.3, .16, .02, -.12, -.26].flatMap(y => [[.24, y - .1], [-.24, y - .1]] as [number, number][]);
  // The midrib, then the side veins, each curving a little.
  ctx.lineWidth = width * 1.3;
  ctx.beginPath(); ctx.moveTo(0, from * k); ctx.lineTo(0, (shape === MAPLE ? -.6 : -.56) * k); ctx.stroke();
  ctx.lineWidth = width;
  for (const [x, y] of tips) {
    if (shape === MAPLE && x === 0) continue;
    const sx = 0, sy = shape === MAPLE ? from : y + .14;
    ctx.beginPath(); ctx.moveTo(sx * k, sy * k);
    ctx.quadraticCurveTo(x * .45 * k, (sy + (y - sy) * .7) * k, x * .92 * k, y * .92 * k);
    ctx.stroke();
  }
}

/** A strip of LEVELS copies of one kind of leaf, from turned away from the
 *  light to facing it. `blur` softens them for far or out-of-focus leaves. */
function strip(kind: number, res: number, blur: number) {
  const pad = Math.ceil(2 + blur * 2.2), cell = res + pad * 2;
  return sprite(`leaf:${kind}:${res}:${blur}`, cell * LEVELS, cell, ctx => {
    const c = KINDS[kind]!, k = res * .8;
    for (let f = 0; f < LEVELS; f++) {
      const lit = f / (LEVELS - 1);
      ctx.save();
      ctx.translate(f * cell + cell / 2, cell / 2 - res * .04);
      // The stem.
      ctx.strokeStyle = c.rim; ctx.lineWidth = Math.max(.8, res * .03); ctx.lineCap = 'round';
      ctx.beginPath(); ctx.moveTo(0, .26 * k); ctx.quadraticCurveTo(.02 * k, .45 * k, -.03 * k, .58 * k); ctx.stroke();
      outline(ctx, c.shape, k);
      ctx.save();
      ctx.clip();
      // Lighter by the stem, deepening to the edges.
      const g = ctx.createRadialGradient(0, .12 * k, 0, 0, 0, .62 * k);
      g.addColorStop(0, c.inner); g.addColorStop(.55, c.outer); g.addColorStop(1, c.rim);
      ctx.fillStyle = g; ctx.fillRect(-k, -k, k * 2, k * 2);
      // A few darker freckles and a touch of shading down one side.
      const side = ctx.createLinearGradient(-.5 * k, 0, .5 * k, 0);
      side.addColorStop(0, 'rgba(60,20,0,.16)'); side.addColorStop(.5, 'rgba(60,20,0,0)'); side.addColorStop(1, 'rgba(255,230,180,.08)');
      ctx.fillStyle = side; ctx.fillRect(-k, -k, k * 2, k * 2);
      ctx.fillStyle = 'rgba(80,28,6,.18)';
      for (const [x, y, r] of [[.16, -.2, .035], [-.22, .02, .028], [.05, .1, .022], [-.08, -.34, .02]] as const) {
        ctx.beginPath(); ctx.arc(x * k, y * k, r * k, 0, TAU); ctx.fill();
      }
      veins(ctx, c.shape, k, c.vein, Math.max(.6, res * .018));
      // Turned away it falls into shadow; facing the sun it glows.
      ctx.fillStyle = lit < .5 ? `rgba(40,10,0,${(.5 - lit) * 1.1})` : `rgba(255,236,190,${(lit - .5) * .5})`;
      ctx.fillRect(-k, -k, k * 2, k * 2);
      ctx.restore();
      ctx.restore();
    }
    if (blur) softenCanvas(ctx, cell * LEVELS, cell, blur);
  });
}

/** The warm haze of low sun, up and to the right. */
function haze() {
  return sprite('leaf-haze', 96, 32, (ctx, w, h) => {
    const g = ctx.createRadialGradient(w * .8, -h * .1, 0, w * .8, -h * .1, w * .7);
    g.addColorStop(0, 'rgba(255,218,150,.5)'); g.addColorStop(.25, 'rgba(255,190,110,.17)'); g.addColorStop(.6, 'rgba(255,160,80,.04)'); g.addColorStop(1, 'rgba(255,150,70,0)');
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, h);
  });
}

/** A warm mote of light: a soft round glow. */
function mote() {
  return sprite('leaf-mote', 32, 32, (ctx, w) => {
    const r = w / 2, g = ctx.createRadialGradient(r, r, 0, r, r, r);
    g.addColorStop(0, 'rgba(255,240,200,1)'); g.addColorStop(.18, 'rgba(255,214,150,.7)');
    g.addColorStop(.45, 'rgba(255,170,90,.16)'); g.addColorStop(1, 'rgba(255,150,70,0)');
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
  });
}

function pickKind(rand: () => number) {
  let k = rand();
  for (let i = 0; i < KINDS.length; i++) { k -= KINDS[i]!.weight; if (k <= 0) return i; }
  return 0;
}

function make(rand: () => number, scale: number, z: number): Leaf {
  const swing = z > .3 && z < .9 && rand() < .4;
  return {
    kind: pickKind(rand), x: 0, y: 0, vx: 0, vy: 0, z, swing, tumble: z < .9 && rand() < .35,
    size: (z > .9 ? 70 : 18 + z * 30) * (.85 + rand() * .3) * scale,
    phase: rand() * TAU, rate: 1.5 + rand() * .9, reach: (16 + rand() * 18) * scale * (.5 + z),
    spin: rand() * TAU, flip: rand() * TAU, roll: rand() * TAU,
    spinRate: (rand() < .5 ? -1 : 1) * (.4 + rand() * 1.6), flipRate: (rand() < .5 ? -1 : 1) * (.7 + rand() * 1.8), rollRate: (rand() - .5) * .8,
    seed: rand() * 100,
  };
}

const depthOf = (rand: () => number) => rand() < .3 ? .08 + rand() * .24 : .38 + rand() * .47;

/** Where a leaf's width (u), length (v) and face (n) point. */
function turn(p: Leaf) {
  let spin = p.spin, flip = p.flip, roll = p.roll;
  if (p.swing) {
    // Seesawing: tipped back and seen a little from above, rocking up at
    // the end of each swing.
    const s = Math.sin(p.phase);
    spin = p.spin * .15 - s * .6; flip = .7 + .25 * Math.cos(p.phase * 2); roll = -s * .4 + p.roll * .1;
  } else if (p.tumble) {
    // Passing quickly through edge-on, lingering face-on.
    flip = p.flip - .35 * Math.sin(2 * p.flip);
  } else {
    // Rocking to and fro as it spins, never quite turning right over.
    flip = Math.sin(p.flip) * 1.05; roll = Math.sin(p.roll * 1.7 + p.seed) * .55;
  }
  return orient(spin, flip, roll);
}

const leaves: Fx<State> = {
  warm: 6,
  setup(box, rand) {
    const scale = clamp(.45 + .55 * box.h / 240, .62, 1.1);
    // Smaller boxes draw everything smaller, so they need more of it for the same look.
    const fill = 1 / (scale * scale);
    const n = count(box, 1.4 * fill, 9, 34), near = count(box, .06, 1, 2);
    const leaves: Leaf[] = [];
    for (let i = 0; i < n + near; i++) {
      const p = make(rand, scale, i < near ? .92 + rand() * .08 : depthOf(rand));
      p.x = rand() * box.w; p.y = rand() * (box.h + p.size * 2) - p.size;
      leaves.push(p);
    }
    leaves.sort((a, b) => a.z - b.z);
    const motes = Array.from({ length: count(box, .9 * fill, 5, 26) }, () => ({
      x: rand() * box.w, y: rand() * box.h, size: (5 + rand() * rand() * 9) * scale, seed: rand() * 100, life: rand(), span: 4 + rand() * 5,
    }));
    return { leaves, motes, rand, scale, edge: 70 * scale, seed: rand() * 50 };
  },
  update(s, box, t, dt) {
    const { w, h } = box, edge = s.edge;
    const breeze = (8 + 10 * noise1(t * .06 + s.seed)) * s.scale;
    for (let i = 0; i < s.leaves.length; i++) {
      const p = s.leaves[i]!, depth = .45 + p.z * .8;
      if (p.swing) {
        // A pendulum fall: it glides side to side like a swing, dipping
        // through the middle of each swing and rising a little at its ends
        // before sliding back.
        p.phase += p.rate * dt;
        const c = Math.cos(p.phase), sn = Math.sin(p.phase), reach = p.reach * (.75 + .4 * noise1(p.seed + t * .15));
        p.vx = breeze * depth + reach * p.rate * c;
        p.vy = 24 * s.scale * depth - reach * .36 * p.rate * 2 * sn * c;
        p.spin += p.spinRate * .2 * dt;
      } else {
        const pace = .8 + .4 * noise1(p.seed + t * .2);
        p.spin += p.spinRate * pace * dt; p.flip += p.flipRate * pace * dt; p.roll += p.rollRate * dt;
        const o = turn(p);
        // Flat to the fall it floats; edge-on it drops faster. Tipped, it glides.
        const fall = 34 * (1.2 - .6 * Math.abs(o.ny)) * s.scale * depth;
        const glide = 40 * o.nx * o.ny * s.scale * depth;
        const ease = 1 - Math.exp(-dt * 2.2);
        p.vx += (breeze * depth + glide - p.vx) * ease;
        p.vy += (fall - p.vy) * ease;
      }
      p.x += p.vx * dt; p.y += p.vy * dt;
      if (p.x > w + edge) p.x -= w + edge * 2;
      else if (p.x < -edge) p.x += w + edge * 2;
      if (p.y - p.size > h + 4) {
        // Gone below: a new leaf comes in above the top.
        const fresh = make(s.rand, s.scale, p.z > .9 ? .92 + s.rand() * .08 : depthOf(s.rand));
        fresh.x = s.rand() * (w + edge * 2) - edge; fresh.y = -fresh.size - s.rand() * 20 * s.scale;
        s.leaves[i] = fresh;
      }
    }
    s.leaves.sort((a, b) => a.z - b.z);
    // Motes rise slowly on the warm air and wander.
    for (const m of s.motes) {
      m.life += dt / m.span;
      m.x += (4 + 10 * noise2(m.seed, t * .1)) * s.scale * dt;
      m.y += (-3 + 6 * noise2(m.seed + 9, t * .1)) * s.scale * dt;
      if (m.life >= 1) { m.life = 0; m.x = s.rand() * w; m.y = s.rand() * h; }
    }
  },
  draw(ctx, s, box, t) {
    const { w, h, dpr } = box;
    // Warm low sun in the air.
    ctx.globalCompositeOperation = 'lighter';
    ctx.globalAlpha = .34 + .06 * Math.sin(t * .3);
    ctx.drawImage(haze(), 0, 0, 96, 32, 0, 0, w, h);
    ctx.globalCompositeOperation = 'source-over';

    const res = Math.min(112, Math.ceil(40 * s.scale * dpr / 4) * 4);
    for (const p of s.leaves) {
      const o = turn(p);
      const facing = Math.abs(o.nx * LIGHT[0] + o.ny * LIGHT[1] + o.nz * LIGHT[2]);
      const lit = clamp(.18 + .78 * facing);
      const near = p.z > .9, far = p.z < .34;
      // Out-of-focus leaves are painted small (blur hides detail, and is slow to
      // paint); far ones too, which softens them a little.
      const r = near ? 56 : far ? Math.max(20, res >> 1) : res;
      const sheet = strip(p.kind, r, near ? 2 : 0);
      const cell = sheet.height, unit = p.size / (r * .8 * 1.18);
      // Far leaves are veiled by the haze.
      ctx.globalAlpha = near ? .92 : far ? .45 + p.z * 1.4 : 1;
      ctx.setTransform(dpr * unit * o.ux, dpr * unit * o.uy, dpr * unit * o.vx, dpr * unit * o.vy, dpr * p.x, dpr * p.y);
      ctx.drawImage(sheet, Math.round(lit * (LEVELS - 1)) * cell, 0, cell, cell, -cell / 2, -cell / 2, cell, cell);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    // Motes of light drifting in the warm air, glowing and fading.
    ctx.globalCompositeOperation = 'lighter';
    const dot = mote();
    for (const m of s.motes) {
      // Glows up and fades away over its life, shimmering a little.
      const a = hump(m.life) * (.75 + .25 * Math.sin(t * 2.3 + m.seed));
      ctx.globalAlpha = a * a * .85;
      ctx.drawImage(dot, 0, 0, 32, 32, m.x - m.size / 2, m.y - m.size / 2, m.size, m.size);
    }
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = 1;
  },
};
export default leaves;
