// Fireflies: a dusky meadow at the bottom of the header, a soft low mist,
// and fireflies drifting over the grass. Each one wanders its own winding path,
// now and then hanging still and bobbing, and glows on its own rhythm: a long
// dim stretch, a slow swell, then a brief bright flash that lights the air
// around it. Far ones are tiny and faint, a couple of close ones are big and
// out of focus, and the grass sways in a light breeze.
import type { Box, Fx } from './engine.ts';
import { clamp, count, glow, lerp, noise3, smooth } from './kit.ts';
import { bloom, dab, dabOval, falloff, radial, scaleFor } from './_sparks.ts';

type Fly = {
  depth: number;          // 0 far .. 1 near
  hx: number; hy: number; // home, CSS px
  rx: number; ry: number; // how far it roams from home
  seed: number;
  wander: number;         // its own clock along its path: slows right down when it hovers
  beat: number;           // where it is in its glow cycle, 0..1
  rate: number;           // glow cycles a second
  double: boolean;        // some kinds flash twice
  x: number; y: number; light: number;
};
type Blade = { x: number; tall: number; base: number; lean: number; bend: number; seed: number };
type State = { flies: Fly[]; back: Blade[]; front: Blade[]; k: number; camX: number; camY: number };

// Firefly light: a white-yellow heart, yellow-green glow, a long greenish tail.
const heart = () => radial('firefly-heart', 64, r => {
  const a = Math.max(falloff(r, .14), (1 - smooth(0, .16, r)));
  return [lerp(255, 215, smooth(.05, .4, r)), 255, lerp(225, 80, smooth(.03, .35, r)), a];
});
const halo = () => radial('firefly-halo', 128, r => [lerp(235, 150, r), lerp(255, 235, r), lerp(130, 60, r), bloom(r)]);
// Out of focus: a soft disc with a gently brighter rim.
const bokeh = () => radial('firefly-bokeh', 96, r => [lerp(215, 175, r), 255, lerp(90, 50, r), (.5 + .5 * Math.exp(-r * r / .08) + .25 * smooth(.6, .85, r)) * (1 - smooth(.82, 1, r))]);

// One glow cycle: a dim stretch, a slow swell, a brief bright flash, then an
// afterglow fading back down. p is 0..1.
function pulse(p: number, double: boolean) {
  const swell = smooth(.3, .8, p) * .55;
  const fall = 1 - smooth(.84, 1, p);
  const d = (p - .84) / .035;
  let flash = Math.exp(-d * d);
  if (double) { const d2 = (p - .93) / .025; flash += Math.exp(-d2 * d2) * .75; }
  return clamp(.07 + swell * fall + flash * .9);
}

function blades(box: Box, rand: () => number, n: number, tallest: number, k: number): Blade[] {
  const out: Blade[] = [];
  for (let i = 0; i < n; i++) {
    const x = (i + rand()) / n * (box.w + 40) - 20;
    // Clumps: taller where the noise is high, short gaps between, and now and
    // then one long blade arching over.
    const clump = .3 + .7 * smooth(-.45, .45, noise3(x * .011, 3.1, tallest));
    const long = rand() < .12 ? 1.25 + rand() * .45 : .35 + .6 * rand();
    const tall = tallest * clump * long;
    out.push({
      x, tall, base: (1.1 + rand() * 1.6) * k * (.7 + .3 * long),
      lean: (rand() - .5) * .45 + (long > 1.2 ? (rand() < .5 ? -.35 : .35) : 0), bend: (rand() - .5) * .8, seed: rand() * 50,
    });
  }
  return out;
}

const fireflies: Fx<State> = {
  warm: 6,
  setup(box, rand) {
    const k = scaleFor(box), { w, h } = box;
    const n = count(box, 1.45, 10, 38);
    const near = w * h > 60000 ? 2 : 1;
    const flies: Fly[] = [];
    for (let i = 0; i < n + near; i++) {
      // Most are far or middling; the last one or two are close.
      const depth = i >= n ? .85 + rand() * .15 : i < n * .55 ? rand() * .35 : .35 + rand() * .4;
      // Thicker near the meadow, sparser up high.
      const hy = h * lerp(.18, .86, Math.sqrt(rand()));
      flies.push({
        depth, hx: rand() * w, hy, rx: w * (.08 + .12 * rand()), ry: h * (.1 + .12 * rand()),
        seed: rand() * 200, wander: rand() * 100, beat: rand(), rate: 1 / (3.2 + rand() * 4.5),
        double: rand() < .3, x: 0, y: 0, light: 0,
      });
    }
    // Draw far to near.
    flies.sort((a, b) => a.depth - b.depth);
    const grass = h * .2;
    return {
      flies, k, camX: 0, camY: 0,
      back: blades(box, rand, Math.round(w / 3.5), grass * .7, k),
      front: blades(box, rand, Math.round(w / 6), grass, k * 1.25),
    };
  },
  update(s, _box, t, dt) {
    // A slow drift of the eye, so near things slide past far ones.
    s.camX = noise3(t * .05, 1.7, 9) * 10;
    s.camY = noise3(t * .04, 7.3, 9) * 3;
    for (const f of s.flies) {
      // Speed along its path: mostly cruising, sometimes almost hanging still.
      const pace = lerp(.06, 1, smooth(-.25, .3, noise3(t * .13, f.seed, 4)));
      f.wander += dt * pace * (.11 + f.depth * .05);
      // The glow rhythm drifts a little, so no two cycles are quite the same.
      f.beat = (f.beat + dt * f.rate * (.8 + .4 * (.5 + .5 * noise3(t * .1, f.seed, 8)))) % 1;
      const u = f.wander;
      const nx = noise3(u, f.seed, 0) * .75 + noise3(u * 2.7, f.seed, 1) * .25;
      const ny = noise3(u, f.seed, 2) * .75 + noise3(u * 2.7, f.seed, 3) * .25;
      // A little bob while it hovers.
      const bob = Math.sin(t * (2.1 + f.seed % 1) + f.seed) * (1.5 - pace) * 1.2 * s.k;
      const par = .3 + f.depth * .9;
      f.x = f.hx + nx * f.rx * 1.6 + s.camX * par;
      f.y = f.hy + ny * f.ry * 1.6 + bob + s.camY * par;
      f.light = pulse(f.beat, f.double);
    }
  },
  draw(ctx, s, box, t) {
    const { w, h, dpr } = box, k = s.k;
    ctx.globalCompositeOperation = 'lighter';

    // Dusk: a cool glow low over the meadow, slowly breathing.
    for (let i = 0; i < 3; i++) {
      const x = w * (.2 + .3 * i) + noise3(t * .03, i * 5, 1) * w * .15;
      dabOval(ctx, dpr, glow('#3f7d6a', .02), x, h * .97, w * .75, w * .75 * .28, 0, .2 + .07 * noise3(t * .08, i * 3, 2));
    }

    const far = s.flies.filter(f => f.depth < .35), mid = s.flies.filter(f => f.depth >= .35 && f.depth < .8), near = s.flies.filter(f => f.depth >= .8);
    drawFlies(ctx, far, k);
    ctx.globalCompositeOperation = 'source-over';
    drawGrass(ctx, s.back, box, t, s.camX * .45, 'rgba(14,22,18,.92)');
    ctx.globalCompositeOperation = 'lighter';
    drawFlies(ctx, mid, k);
    ctx.globalCompositeOperation = 'source-over';
    drawGrass(ctx, s.front, box, t, s.camX * .9, 'rgba(4,7,6,.97)');
    ctx.globalCompositeOperation = 'lighter';
    drawFlies(ctx, near, k);
  },
};

function drawFlies(ctx: CanvasRenderingContext2D, flies: Fly[], k: number) {
  for (const f of flies) {
    const L = f.light, d = f.depth;
    if (d >= .8) {
      // Close and out of focus: a big soft disc and a wide glow.
      const size = (24 + 14 * (d - .8) * 5) * k;
      dab(ctx, halo(), f.x, f.y, size * 4.5, L * L * .7);
      dab(ctx, bokeh(), f.x, f.y, size * (.94 + .06 * L), L * L * L * .8);
      continue;
    }
    const near = d / .8, dim = lerp(.45, 1, near), size = lerp(.5, 1, near) * k;
    // The light it throws on the air: a wide faint bloom while it's bright...
    if (L > .2) dab(ctx, halo(), f.x, f.y, 170 * size, (L - .2) * .45 * dim);
    // ...a tighter glow around it...
    dab(ctx, halo(), f.x, f.y, 64 * size * (.55 + .5 * L), (.2 + 1.3 * L) * dim);
    // ...and the glowing body.
    dab(ctx, heart(), f.x, f.y, 17 * size * (.7 + .45 * L), (.4 + .9 * L) * dim);
  }
}

// One layer of grass blades, filled as a single shape, swaying on the breeze.
function drawGrass(ctx: CanvasRenderingContext2D, blades: Blade[], box: Box, t: number, shift: number, color: string) {
  const h = box.h;
  ctx.globalAlpha = 1;
  ctx.fillStyle = color;
  ctx.beginPath();
  for (const b of blades) {
    const x = b.x + shift;
    const sway = noise3(t * .35 + b.x * .004, b.seed, 5) * .35 + Math.sin(t * 1.3 + b.x * .03) * .05;
    const lean = b.lean + sway, droop = lean * lean * .45;
    const tipX = x + lean * b.tall, tipY = h - b.tall * (1 - droop);
    const midX = x + lean * b.tall * .3 + b.bend * b.tall * .15, midY = h - b.tall * .6;
    ctx.moveTo(x - b.base, h + 1);
    ctx.quadraticCurveTo(midX - b.base * .6, midY, tipX, tipY);
    ctx.quadraticCurveTo(midX + b.base * .6, midY, x + b.base, h + 1);
  }
  ctx.fill();
}

export default fireflies;
