// Spirit wisps: will-o'-the-wisps drifting through the dark. Each is a small
// ghostly flame of blue-cyan light, a soft teardrop with a bright heart in a
// wide pale aura, flickering and leaning back as it glides. Behind it a faint
// smoky trail of light curls away and fades from cyan to violet, and a few
// tiny motes circle it, passing in front and behind.
import { sprite, type Box, type Fx } from './engine.ts';
import { clamp, lerp, noise3, smooth, TAU, type RGB } from './kit.ts';
import { beam, bloom, curl, dab, falloff, radial, scaleFor, streak } from './_sparks.ts';

type Mote = { angle: number; speed: number; radius: number; tilt: number; lean: number; seed: number };
type Wisp = {
  x: number; y: number; vx: number; vy: number; seed: number;
  hx: number; hy: number;        // the middle of the patch it wanders over
  heading: number; size: number; owed: number; motes: Mote[];
  smoke: Puff[]; head: number;   // its trail of smoke, oldest to newest from head
};
type Puff = { x: number; y: number; vx: number; vy: number; age: number; seed: number };
type Dust = { x: number; y: number; seed: number; size: number };
type State = { rand: () => number; wisps: Wisp[]; dust: Dust[]; k: number; air: { x: number; y: number } };
// The trail is a chain of points let go from the flame's tip, joined up into a
// thin ribbon of smoke that curls, widens and fades.
const SMOKE_EVERY = 1 / 14, SMOKE_LIFE = 3.6, SMOKE_N = Math.ceil(SMOKE_LIFE / SMOKE_EVERY) + 1;

// The smoke of light ages from cyan through blue into violet.
const SMOKE: RGB[] = [[90, 200, 255], [80, 165, 255], [95, 135, 255], [115, 115, 250], [135, 100, 240], [150, 90, 225]];
const smokeAt = (i: number) => streak('wisp-smoke:' + i, SMOKE[i]!);
const aura = () => radial('wisp-aura', 128, r => [lerp(150, 50, r), lerp(230, 120, r), 255, bloom(r)]);
const heart = () => radial('wisp-heart', 48, r => [lerp(255, 170, smooth(0, .5, r)), lerp(255, 240, smooth(0, .5, r)), 255, falloff(r, .16)]);
const mote = () => radial('wisp-mote', 32, r => [lerp(255, 150, smooth(0, .4, r)), lerp(255, 230, smooth(0, .4, r)), 255, falloff(r, .14)]);
const moteTrail = () => streak('wisp-mote', [160, 225, 255]);

// The flame: a soft teardrop of light, blue at its edge, cyan within and
// white low in the middle. Painted once, as nested blurred teardrops.
const FLAME_W = 80, FLAME_H = 140, BASE_Y = 104, R = 20, TALL = 2.7;
function teardrop(ctx: CanvasRenderingContext2D, scale: number, lift: number) {
  const r = R * scale, h = R * TALL * scale, cx = FLAME_W / 2, cy = BASE_Y - lift;
  ctx.beginPath();
  ctx.moveTo(cx, cy - h);
  ctx.bezierCurveTo(cx + r * .28, cy - h * .6, cx + r * 1.04, cy - h * .4, cx + r, cy);
  ctx.arc(cx, cy, r, 0, Math.PI);
  ctx.bezierCurveTo(cx - r * 1.04, cy - h * .4, cx - r * .28, cy - h * .6, cx, cy - h);
  ctx.closePath();
}
const flame = () => sprite('wisp-flame', FLAME_W, FLAME_H, ctx => {
  ctx.globalCompositeOperation = 'lighter';
  // scale, lift, colour, blur
  const layers: [number, number, string, number][] = [
    [1.05, 0, 'rgba(40,90,255,.22)', 14], [.86, 3, 'rgba(50,150,255,.2)', 10], [.66, 6, 'rgba(70,205,255,.2)', 8],
    [.46, 8, 'rgba(140,235,255,.22)', 7],
  ];
  for (const [scale, lift, color, blur] of layers) {
    ctx.shadowColor = color; ctx.shadowBlur = blur; ctx.fillStyle = color;
    teardrop(ctx, scale, lift); ctx.fill();
  }
  // The brightest part, low in the middle.
  ctx.shadowColor = 'rgba(220,250,255,.5)'; ctx.shadowBlur = 8; ctx.fillStyle = 'rgba(220,250,255,.32)';
  ctx.beginPath(); ctx.ellipse(FLAME_W / 2, BASE_Y - 8, R * .32, R * .55, 0, 0, TAU); ctx.fill();
  // The flame thins out into nothing at the top, and is dimmer at its very base.
  ctx.shadowBlur = 0; ctx.globalCompositeOperation = 'destination-in';
  const top = BASE_Y - R * TALL - 6, fade = ctx.createLinearGradient(0, top, 0, BASE_Y + R + 6);
  fade.addColorStop(0, 'rgba(0,0,0,.15)'); fade.addColorStop(.22, 'rgba(0,0,0,.7)'); fade.addColorStop(.5, '#000');
  fade.addColorStop(.86, 'rgba(0,0,0,.8)'); fade.addColorStop(1, 'rgba(0,0,0,.3)');
  ctx.fillStyle = fade; ctx.fillRect(0, 0, FLAME_W, FLAME_H);
});

const wisps: Fx<State> = {
  warm: 8,
  setup(box, rand) {
    // Smaller in short boxes, so a flame and its trail always fit.
    const { w, h } = box, k = Math.min(scaleFor(box), clamp(h / 200, .4, 1));
    const n = Math.round(clamp(w * h / 55000, 2, 3));
    const list: Wisp[] = [];
    for (let i = 0; i < n; i++) {
      // Spread over the right of the header, clear of the avatar and name.
      const hx = w * lerp(.45, .82, n === 1 ? .5 : i / (n - 1)) + (rand() - .5) * w * .05;
      const hy = h * (.55 + rand() * .15);
      const motes: Mote[] = Array.from({ length: 3 + Math.floor(rand() * 3) }, () => ({
        angle: rand() * TAU, speed: (.9 + rand() * 1.1) * (rand() < .7 ? 1 : -1), radius: 24 + rand() * 14,
        tilt: .25 + rand() * .3, lean: (rand() - .5) * .8, seed: rand() * 100,
      }));
      const smoke = Array.from({ length: SMOKE_N }, () => ({ x: hx, y: hy, vx: 0, vy: 0, age: SMOKE_LIFE, seed: rand() * 100 }));
      list.push({ x: hx, y: hy, vx: 0, vy: 0, seed: rand() * 100, hx, hy, heading: rand() * TAU, size: .85 + rand() * .3, owed: 0, motes, smoke, head: 0 });
    }
    const dust: Dust[] = Array.from({ length: Math.round(clamp(w * h / 6000, 8, 30) * box.dense) }, () => ({
      x: rand() * w, y: rand() * h, seed: rand() * 100, size: .6 + rand() * .8,
    }));
    return { rand, wisps: list, dust, k, air: { x: 0, y: 0 } };
  },
  update(s, box, t, dt) {
    const { w, h } = box, k = s.k, air = s.air;
    for (const p of s.wisps) {
      // Glide on a slowly turning heading, steered gently back towards its
      // patch, slowing now and then as if it paused to look around.
      const home = Math.atan2(p.hy - p.y, (p.hx - p.x) * .45);
      const away = clamp(Math.hypot((p.x - p.hx) / (w * .11), (p.y - p.hy) / (h * .22)) - .3);
      p.heading += (noise3(t * .12, p.seed, 0) * 1.4 + Math.sin(home - p.heading) * away * 2.6) * dt;
      // Keep a little apart from the others.
      for (const o of s.wisps) {
        if (o === p) continue;
        const dx = p.x - o.x, dy = p.y - o.y, d = Math.hypot(dx, dy) / (110 * k);
        if (d < 1 && d > 0) { p.vx += dx / (d * 110 * k) * (1 - d) * 14 * k * dt; p.vy += dy / (d * 110 * k) * (1 - d) * 8 * k * dt; }
      }
      const pace = (5 + 9 * smooth(-.4, .4, noise3(t * .09, p.seed, 1))) * k;
      const grip = 1 - Math.exp(-dt * 1.5);
      p.vx += (Math.cos(p.heading) * pace - p.vx) * grip;
      p.vy += (Math.sin(p.heading) * pace * .55 - p.vy) * grip;
      p.x += p.vx * dt; p.y += p.vy * dt;
      for (const m of p.motes) m.angle += m.speed * dt;
      // Smoke of light streams off the flame's tip and is left behind.
      p.owed += dt / SMOKE_EVERY;
      while (p.owed >= 1) {
        p.owed--;
        const tip = flameTip(p, t, k), q = p.smoke[p.head]!;
        p.head = (p.head + 1) % SMOKE_N;
        q.x = tip.x; q.y = tip.y + 6 * k; q.vx = p.vx * .2; q.vy = -16 * k; q.age = 0; q.seed = s.rand() * 100;
      }
      for (const q of p.smoke) {
        if (q.age >= SMOKE_LIFE) continue;
        q.age += dt;
        // It curls in the still air and drifts slowly up.
        curl(q.x * .011, q.y * .011, t * .15 + p.seed, air);
        const life = q.age / SMOKE_LIFE, curlBy = 20 * k * smooth(0, .4, life);
        // A faint breeze carries it off to one side.
        const breeze = noise3(t * .05, p.seed, 9) * 10 * k;
        q.vx += (air.x * curlBy + breeze * life - q.vx) * dt * .8; q.vy += (air.y * curlBy - 8 * k - q.vy) * dt * .8;
        q.x += q.vx * dt; q.y += q.vy * dt;
      }
    }
    for (const d of s.dust) {
      d.x += (noise3(d.y * .01, t * .05, d.seed) * 4 + 1) * k * dt; d.y += (noise3(d.x * .01, t * .05, d.seed + 5) * 3 - 1.2) * k * dt;
      if (d.x > w + 5) d.x -= w + 10; else if (d.x < -5) d.x += w + 10;
      if (d.y < -5) d.y += h + 10; else if (d.y > h + 5) d.y -= h + 10;
    }
  },
  draw(ctx, s, box, t) {
    const k = s.k;
    ctx.globalCompositeOperation = 'lighter';

    // Faint spirit dust hanging in the air.
    for (const d of s.dust) {
      const glow = .5 + .5 * noise3(t * .6, d.seed, 2);
      dab(ctx, mote(), d.x, d.y, 5 * k * d.size, .1 + .3 * glow * glow);
    }

    // The smoky trails: each a ribbon from the oldest point to the newest.
    for (const p of s.wisps) {
      for (let n = 0; n < SMOKE_N - 1; n++) {
        const a = p.smoke[(p.head + n) % SMOKE_N]!, b = p.smoke[(p.head + n + 1) % SMOKE_N]!;
        if (a.age >= SMOKE_LIFE || b.age >= SMOKE_LIFE) continue;
        const life = a.age / SMOKE_LIFE;
        const fade = smooth(.06, .3, life) * (1 - life) ** 1.4;
        const i = Math.min(SMOKE.length - 1, Math.floor(life * SMOKE.length));
        // A fine thread of light inside a wider, fainter haze.
        const wide = k * p.size * lerp(3, 16, life);
        beam(ctx, box.dpr, smokeAt(i), a.x, a.y, b.x, b.y, wide * 3, fade * .13);
        beam(ctx, box.dpr, smokeAt(i), a.x, a.y, b.x, b.y, wide, fade * .13);
      }
    }

    for (const p of s.wisps) {
      const sz = k * p.size;
      // Motes behind the flame first, then the flame, then the motes in front.
      drawMotes(ctx, box, p, t, sz, false);
      drawFlame(ctx, box, p, t, sz);
      drawMotes(ctx, box, p, t, sz, true);
    }
  },
};

// How far the flame leans: back against its motion, and swaying.
const leanOf = (p: Wisp, t: number) => -p.vx * .011 + noise3(t * .9, p.seed, 4) * .2;

// Where the tip of the flame is.
function flameTip(p: Wisp, t: number, k: number) {
  const len = R * TALL * .78 * k * p.size;
  return { x: p.x + leanOf(p, t) * len, y: p.y - len * (1 + p.vy * -.01) };
}

function drawFlame(ctx: CanvasRenderingContext2D, box: Box, p: Wisp, t: number, sz: number) {
  const flick = .86 + .14 * noise3(t * 5, p.seed, 5), dpr = box.dpr;
  // The pale aura around it, wide and soft.
  dab(ctx, aura(), p.x, p.y - 14 * sz, 230 * sz, .55 * flick);
  dab(ctx, aura(), p.x, p.y - 10 * sz, 90 * sz, .65 * flick);
  // The flame, five times over: a body and thinner tongues, each stretching,
  // leaning and flickering on its own, so its edge wavers and its tip curls.
  const img = flame(), unit = sz * .78, drift = leanOf(p, t);
  for (let i = 0; i < 5; i++) {
    // Inner tongues are thinner, and lick higher and further to the side.
    const tall = (1 + i * .07) * (.82 + .36 * noise3(t * (2.2 + i * .7), p.seed, 10 + i));
    const lean = drift * (1 + i * .3) + noise3(t * (1.6 + i * .6), p.seed, 20 + i) * (.08 + i * .1);
    const wide = (1 - i * .16) * (.92 + .12 * noise3(t * 3.1, p.seed, 30 + i));
    const sx = unit * wide, sy = unit * tall * (1 - p.vy * .004);
    ctx.setTransform(sx * dpr, 0, -lean * sy * dpr, sy * dpr, p.x * dpr, p.y * dpr);
    ctx.globalAlpha = (i === 0 ? .85 : .5) * flick;
    ctx.drawImage(img, 0, 0, FLAME_W, FLAME_H, -FLAME_W / 2, -BASE_Y, FLAME_W, FLAME_H);
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  // Its bright heart, low in the flame.
  dab(ctx, heart(), p.x, p.y - 6 * sz, 22 * sz * flick, .75);
}

function drawMotes(ctx: CanvasRenderingContext2D, box: Box, p: Wisp, t: number, sz: number, front: boolean) {
  const cy = p.y - 15 * sz;
  for (const m of p.motes) {
    const z = Math.sin(m.angle);
    if ((z > 0) !== front) continue;
    const r = m.radius * sz * (.9 + .15 * noise3(t * .5, m.seed, 1));
    const at = (a: number) => {
      const ox = Math.cos(a) * r, oy = Math.sin(a) * r * m.tilt;
      return [p.x + ox * Math.cos(m.lean) - oy * Math.sin(m.lean), cy + ox * Math.sin(m.lean) + oy * Math.cos(m.lean)] as const;
    };
    const [x, y] = at(m.angle), [bx, by] = at(m.angle - .22 * Math.sign(m.speed));
    const near = .6 + .4 * z, a = (.45 + .55 * (.5 + .5 * noise3(t * 1.5, m.seed, 2))) * (front ? 1 : .5);
    // A short streak along its orbit, and the mote.
    beam(ctx, box.dpr, moteTrail(), bx, by, x, y, 3.4 * sz * near, a * .3);
    dab(ctx, mote(), x, y, 9 * sz * near, a);
  }
}
export default wisps;
