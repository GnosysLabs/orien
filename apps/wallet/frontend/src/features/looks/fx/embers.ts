// Embers: hot sparks rising from a fire just below the header. They ride the
// heat up in swirling eddies, flicker, and leave short glowing trails; they
// cool as they climb, from white-yellow through orange to a deep red, and fade
// out. A low warm glow breathes along the bottom edge, and now and then the
// fire cracks and throws up a quick burst of bright sparks.
import type { Box, Fx } from './engine.ts';
import { clamp, count, lerp, noise3, smooth, type RGB } from './kit.ts';
import { beam, bloom, curl, dab, dabOval, falloff, radial, scaleFor, streak } from './_sparks.ts';

const TRAIL = 6; // past positions kept for the trail
type Ember = {
  x: number; y: number; vx: number; vy: number;
  age: number; life: number; heat: number; size: number; depth: number; seed: number;
  spark: boolean;                 // thrown by a burst: smaller, faster, burns out quicker
  hx: Float32Array; hy: Float32Array; head: number; since: number;
};
type State = {
  rand: () => number; embers: Ember[]; k: number; speed: number;
  owed: number; rate: number;     // embers due to be born, and how many a second
  nextBurst: number; flare: number; burstX: number;
  air: { x: number; y: number };
};

// Colour of glowing metal as it cools: 1 white-hot .. 0 barely glowing.
const RAMP: [number, RGB][] = [[1, [255, 248, 220]], [.82, [255, 222, 140]], [.64, [255, 172, 70]], [.46, [250, 118, 34]],
  [.3, [225, 66, 18]], [.16, [170, 32, 10]], [0, [110, 16, 6]]];
function heatColor(v: number): RGB {
  for (let i = 1; i < RAMP.length; i++) {
    const [k1, c1] = RAMP[i - 1]!, [k2, c2] = RAMP[i]!;
    if (v >= k2) { const m = (v - k2) / (k1 - k2); return [lerp(c2[0], c1[0], m), lerp(c2[1], c1[1], m), lerp(c2[2], c1[2], m)]; }
  }
  return RAMP[RAMP.length - 1]![1];
}
// Sprites come in steps of heat; with soft edges the steps don't show.
const STEPS = 14;
const step = (v: number) => Math.round(clamp(v) * (STEPS - 1));
const glowAt = (i: number) => radial('ember-glow:' + i, 64, r => {
  const c = heatColor(i / (STEPS - 1));
  return [c[0], c[1], c[2], bloom(r)];
});
const coreAt = (i: number) => radial('ember-core:' + i, 32, r => {
  const c = heatColor(Math.min(1, i / (STEPS - 1) + .25));
  return [lerp(255, c[0], smooth(0, .4, r)), lerp(250, c[1], smooth(0, .4, r)), lerp(225, c[2], smooth(0, .4, r)), falloff(r, .18)];
});
const trailAt = (i: number) => { const c = heatColor(Math.min(1, i / (STEPS - 1) + .04)); return streak('ember:' + i, [Math.round(c[0]), Math.round(c[1]), Math.round(c[2])]); };
// Close and out of focus: a soft round blur of light.
const bokehAt = (i: number) => radial('ember-bokeh:' + i, 64, r => {
  const c = heatColor(i / (STEPS - 1));
  return [c[0], c[1], c[2], 1 - smooth(.35, 1, r)];
});
// The fire's light along the bottom: orange low down, deep red higher.
const fireGlow = () => radial('ember-fire', 128, r => [255, lerp(130, 40, r), lerp(40, 8, r), bloom(r)]);

// A new ember: reuses one that has burnt out, if there is one.
function spawn(s: State, box: Box, spark: boolean, x?: number) {
  const dead = s.embers.find(e => e.age >= e.life);
  const e = born(s, box, dead, spark, x);
  if (!dead) s.embers.push(e);
}
function born(s: State, box: Box, e: Ember | undefined, spark: boolean, x?: number): Ember {
  const r = s.rand, depth = spark ? .4 + r() * .5 : r() < .07 ? 1 : r() ** 1.15 * .85;
  const ex = x ?? r() * (box.w + 60) - 30, ey = box.h + 4 + r() * 10;
  const out = e ?? { hx: new Float32Array(TRAIL), hy: new Float32Array(TRAIL) } as Ember;
  out.x = ex; out.y = ey; out.depth = depth; out.seed = r() * 100; out.spark = spark; out.age = 0; out.since = 0; out.head = 0;
  if (spark) {
    // Thrown up and out of the fire, fast.
    const a = -Math.PI / 2 + (r() - .5) * 1.3, v = (170 + r() * 150) * s.speed;
    out.vx = Math.cos(a) * v; out.vy = Math.sin(a) * v;
    out.life = .9 + r() * 1.1; out.heat = .9 + r() * .1; out.size = .75 + r() * .35;
  } else {
    out.vx = (r() - .5) * 20; out.vy = -(30 + r() * 30) * s.speed;
    out.life = (3 + r() * 2.8) * (.8 + depth * .3); out.heat = .5 + r() * .45; out.size = .7 + r() * .6;
  }
  out.hx.fill(ex); out.hy.fill(ey);
  return out;
}

const embers: Fx<State> = {
  warm: 6,
  setup(box, rand) {
    const n = count(box, 2.8, 16, 70);
    const speed = clamp(box.h / 240, .55, 1.15);
    const s: State = {
      rand, embers: [], k: scaleFor(box), speed, owed: 0, rate: 0, nextBurst: 1 + rand() * 2, flare: 0, burstX: box.w / 2,
      air: { x: 0, y: 0 },
    };
    // Born at the rate that keeps about n in the air.
    s.rate = n / 3.6;
    return s;
  },
  update(s, box, t, dt) {
    const { w, h } = box;
    // New embers, a steady trickle that surges and eases with the fire.
    s.owed += dt * s.rate * (.75 + .5 * (.5 + .5 * noise3(t * .4, 3, 3)));
    while (s.owed >= 1) { s.owed--; spawn(s, box, false); }
    // Now and then the fire cracks and throws up a handful of sparks.
    s.nextBurst -= dt;
    if (s.nextBurst <= 0) {
      s.burstX = w * (.15 + .8 * s.rand());
      const n = 4 + Math.floor(s.rand() * 5);
      for (let i = 0; i < n; i++) spawn(s, box, true, s.burstX + (s.rand() - .5) * 16);
      s.nextBurst = 2.2 + s.rand() * 4.5;
      s.flare = 1;
    }
    s.flare = Math.max(0, s.flare - dt * 1.6);

    const air = s.air, grip = 1 - Math.exp(-dt * 2.2);
    for (const e of s.embers) {
      if (e.age >= e.life) continue;
      e.age += dt;
      const up = clamp(1 - e.y / h);
      // The heat swirls in eddies that grow as it rises, and leans with a slow breeze.
      curl(e.x * .008, e.y * .008 + t * .3, t * .22 + e.depth * 3, air);
      const swirl = (50 + 80 * up) * s.speed * (.6 + e.depth * .6);
      const breeze = noise3(t * .07, 11, 0) * 14 * s.speed;
      const lift = (e.spark ? 30 : 44 + 18 * e.depth) * s.speed * (1 - .3 * up);
      const tx = air.x * swirl + breeze, ty = air.y * swirl * .8 - lift;
      // Sparks fly free at first, then the air catches them.
      const g = e.spark ? grip * smooth(0, .5, e.age) : grip;
      e.vx += (tx - e.vx) * g; e.vy += (ty - e.vy) * g;
      if (e.spark) { const drag = Math.exp(-dt * 1.4); e.vx *= drag; e.vy = e.vy * drag + 20 * dt; }
      const par = .55 + e.depth * .7;
      e.x += e.vx * dt * par; e.y += e.vy * dt * par;
      // Remember where it was, every 1/50 s, for the trail.
      e.since += dt;
      if (e.since >= .022) {
        e.since = 0; e.head = (e.head + 1) % TRAIL;
        e.hx[e.head] = e.x; e.hy[e.head] = e.y;
      }
      if (e.y < -30 || e.x < -60 || e.x > w + 60) e.age = e.life;
    }
  },
  draw(ctx, s, box, t) {
    const { w, h, dpr } = box, k = s.k;
    ctx.globalCompositeOperation = 'lighter';

    // The fire's glow along the bottom, breathing and flaring with each crack.
    const fire = fireGlow();
    for (let i = 0; i < 4; i++) {
      const x = w * (i + .5) / 4 + noise3(t * .15, i * 7, 1) * w * .12;
      const a = .45 + .2 * noise3(t * .9, i * 3, 2) + .08 * noise3(t * 3.1, i, 4);
      dabOval(ctx, dpr, fire, x, h + 10, w * .62, h * .8, 0, a);
      // Hot spots right at the edge, flickering faster.
      const x2 = w * (i + .2) / 4 + noise3(t * .3, i * 5, 6) * w * .1;
      dabOval(ctx, dpr, fire, x2, h + 3, w * .22, h * .2, 0, .35 + .3 * noise3(t * 2.2, i * 9, 3));
    }
    dabOval(ctx, dpr, fire, s.burstX, h + 4, w * .4, h * .55, 0, s.flare * .45);

    for (const e of s.embers) {
      if (e.age >= e.life) continue;
      const life = e.age / e.life;
      // Cooling as it climbs, flickering as it goes, fading out at the end.
      const heat = clamp(e.heat * (1 - life ** 1.7));
      const flick = .75 + .25 * noise3(t * 9, e.seed, 1) + .2 * Math.max(0, noise3(t * 3.3, e.seed, 7));
      const fade = smooth(0, .05, life) * (1 - smooth(.72, 1, life)) * smooth(-20, h * .12, e.y);
      const lit = flick * fade * (.35 + .65 * heat);
      if (lit < .01) continue;
      const i = step(heat), d = e.depth;
      if (d === 1) {
        // A close one, drifting past out of focus.
        const big = k * e.size * 20, deep = step(heat * .8);
        dab(ctx, glowAt(deep), e.x, e.y, big * 3, lit * .5);
        dab(ctx, bokehAt(deep), e.x, e.y, big, lit * .4);
        continue;
      }
      const size = k * e.size * (e.spark ? .85 : lerp(.7, 1.6, d));
      const dim = lerp(.6, 1, d);

      // Its glow, lighting the air around it.
      dab(ctx, glowAt(i), e.x, e.y, size * (34 + 22 * heat), lit * dim * .85);
      // The trail, newest piece brightest.
      const trail = trailAt(i);
      let px = e.x, py = e.y;
      for (let n = 1; n < TRAIL; n++) {
        const q = (e.head - n + TRAIL) % TRAIL, qx = e.hx[q]!, qy = e.hy[q]!;
        const fall = 1 - n / TRAIL;
        beam(ctx, dpr, trail, qx, qy, px, py, size * 3 * (.5 + .5 * fall), lit * dim * fall * .75);
        px = qx; py = qy;
      }
      // The hot core.
      dab(ctx, coreAt(i), e.x, e.y, size * (6 + 3 * heat), lit * Math.min(1, dim * 1.3));
    }
  },
};
export default embers;
