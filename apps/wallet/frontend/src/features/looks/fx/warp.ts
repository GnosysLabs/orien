// Warp speed: jumping to light speed. Stars stream out from a vanishing point
// right of centre, stretched into streaks by their speed: far ones short and
// faint near the middle, near ones long, bright and thick as they rush past
// the edges. The streaks carry a chromatic tint (blue-white cores, violet and
// cyan tails), a soft tunnel of light glows at the vanishing point, and faint
// speed haze flows outward. Every few seconds the drive surges: the streaks
// stretch and the tunnel flares, then it eases back.
import { GAP, sprite, stamp, type Fx } from './engine.ts';
import { clamp, count, glow, lerp, noise1, smooth, TAU } from './kit.ts';

// Streak colours, tail to head: [tail, middle, edge glow].
const INKS: [string, string, string][] = [
  ['150,95,255', '120,170,255', '110,140,255'],   // violet tail, blue body
  ['70,215,255', '140,205,255', '90,190,255'],    // cyan tail
  ['215,110,255', '170,160,255', '160,120,255'],  // orchid tail
  ['120,150,255', '200,220,255', '150,180,255'],  // pale blue-white
];

/** A streak of light along x, tail (left, clear) to head (right, white-hot),
 *  with a soft coloured glow round its core and a rounded head. */
function streak(i: number) {
  const [tail, mid, edge] = INKS[i]!;
  return sprite(`warp:streak:${i}`, 128, 24, (c, w, h) => {
    const y = h / 2;
    // Soft coloured glow.
    let g = c.createLinearGradient(0, 0, w, 0);
    g.addColorStop(0, `rgba(${tail},0)`); g.addColorStop(.45, `rgba(${tail},.18)`); g.addColorStop(.85, `rgba(${edge},.4)`);
    g.addColorStop(.93, `rgba(${edge},.45)`); g.addColorStop(1, `rgba(${edge},0)`);
    c.fillStyle = g;
    for (let k = 0; k < 4; k++) {
      const half = h * (.5 - k * .1);
      c.globalAlpha = .45;
      c.beginPath(); c.ellipse(w * .5, y, w * .5, half, 0, 0, TAU); c.fill();
    }
    // Bright core, white at the head.
    c.globalAlpha = 1;
    g = c.createLinearGradient(0, 0, w, 0);
    g.addColorStop(0, `rgba(${tail},0)`); g.addColorStop(.4, `rgba(${tail},.45)`); g.addColorStop(.75, `rgba(${mid},.85)`);
    g.addColorStop(.92, 'rgba(255,255,255,1)'); g.addColorStop(1, 'rgba(255,255,255,0)');
    c.fillStyle = g;
    c.beginPath(); c.ellipse(w * .5, y, w * .5, h * .11, 0, 0, TAU); c.fill();
  });
}

/** Faint rays fanning out from the middle: the haze of speed. */
function haze() {
  return sprite('warp:haze', 512, 512, (c, w) => {
    const r = w / 2;
    c.translate(r, r);
    let seed = 7;
    const rnd = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
    for (let k = 0; k < 420; k++) {
      const a = rnd() * TAU, wide = .0015 + rnd() * rnd() * .008, from = r * (.06 + rnd() * .25), to = r * (.55 + rnd() * .45);
      const g = c.createLinearGradient(Math.cos(a) * from, Math.sin(a) * from, Math.cos(a) * to, Math.sin(a) * to);
      const tone = rnd() < .5 ? '150,170,255' : rnd() < .5 ? '170,130,255' : '120,210,255';
      g.addColorStop(0, `rgba(${tone},0)`); g.addColorStop(.5, `rgba(${tone},${(.06 + rnd() * .14).toFixed(3)})`); g.addColorStop(1, `rgba(${tone},0)`);
      c.fillStyle = g;
      c.beginPath(); c.moveTo(0, 0);
      c.arc(0, 0, to, a - wide, a + wide); c.closePath(); c.fill();
    }
  });
}

type Star = { a: number; r: number; z: number; ink: number; m: number };
type State = { rand: () => number; vx: number; vy: number; f: number; far: number; stars: Star[]; speed: number; reach: number };

// How far out the stars stream from, in depth units, and how far ahead of
// the eye they're dropped (out of sight past the vanishing point).
const FAR = 7;
/** Seconds of motion each streak shows: enough to hide every frame step. */
const SHUTTER = .17;

/** The drive's speed at time t: a steady cruise, with a surge every few seconds. */
function speed(t: number) {
  const p = (t / 6.5) % 1, surge = Math.pow(.5 - .5 * Math.cos(p * TAU), 5);
  return 1.25 * (1 + 1.1 * surge + .12 * noise1(t * .35));
}

function place(s: State, st: Star, z: number) {
  st.a = s.rand() * TAU;
  // Spread in area, but never too near the axis, so every star leaves the screen.
  st.r = Math.sqrt(lerp(.012, 1, s.rand())) * 1.4;
  st.z = z;
  st.ink = Math.floor(s.rand() * INKS.length);
  st.m = .55 + .45 * s.rand();
}

const warp: Fx<State> = {
  warm: 5,
  setup(box, rand) {
    const { w, h } = box;
    // The vanishing point, right of centre, away from the avatar.
    const vx = w * .7, vy = h * .48, f = h * .55;
    // The farthest corner, so we know when a star is out of sight.
    const reach = Math.hypot(Math.max(vx, w - vx), Math.max(vy, h - vy)) + 30;
    const s: State = { rand, vx, vy, f, far: FAR, stars: [], speed: 1, reach };
    const n = count(box, 24, 90, 440);
    for (let i = 0; i < n; i++) {
      const st: Star = { a: 0, r: 0, z: 0, ink: 0, m: 0 };
      place(s, st, .3 + rand() * (FAR - .3));
      s.stars.push(st);
    }
    return s;
  },
  update(s, _box, t, dt) {
    s.speed = speed(t);
    for (const st of s.stars) {
      st.z -= s.speed * dt;
      // Gone past the edge of the box (tail and all): start again far ahead,
      // where it fades in as a point too small to see appear.
      const tailZ = st.z + s.speed * SHUTTER;
      if (st.z <= .02 || st.r * s.f / tailZ > s.reach) place(s, st, FAR - s.rand() * .6);
    }
  },
  draw(ctx, s, box, t) {
    const { w, h, dpr } = box, { vx, vy, f } = s;
    const surge = clamp((s.speed - 1.25) / 1.4);

    // A deep tunnel of space round the vanishing point.
    ctx.save();
    ctx.translate(vx, vy); ctx.scale(1, .62);
    stamp(ctx, glow('#05040e', 0), 0, 0, h * 4.2, .6);
    ctx.globalCompositeOperation = 'lighter';
    stamp(ctx, glow('#2a1f78', .05), 0, 0, h * 2.8, .35 + .25 * surge);
    stamp(ctx, glow('#1c4fb0', .1), 0, 0, h * 1.4, .3 + .25 * surge);
    ctx.restore();

    // Speed haze: faint rays flowing outward, two copies at different sizes
    // taking turns, so it streams on for ever without a jump.
    ctx.globalCompositeOperation = 'lighter';
    const flow = t * .22 + surge * .1;
    for (let k = 0; k < 2; k++) {
      const p = (flow + k / 2) % 1, size = w * .5 * Math.pow(3, p + .2);
      ctx.save();
      ctx.translate(vx, vy); ctx.rotate(k * 1.3 + t * .02); ctx.scale(1, .8);
      stamp(ctx, haze(), 0, 0, size, (.35 + .35 * surge) * Math.sin(p * Math.PI));
      ctx.restore();
    }

    // The stars, far to near so the near ones lie on top.
    const trail = s.speed * SHUTTER;
    s.stars.sort((p, q) => q.z - p.z);
    for (const st of s.stars) {
      const z = st.z, z2 = z + trail;
      const ca = Math.cos(st.a), sa = Math.sin(st.a);
      const hr = st.r * f / z, tr = st.r * f / z2;
      const hx = vx + ca * hr, hy = vy + sa * hr * .85, tx = vx + ca * tr, ty = vy + sa * tr * .85;
      // Fades in from far away, brighter and thicker as it nears.
      const near = 1 / z;
      const alpha = smooth(FAR, FAR * .62, z) * clamp(.25 + near * .55) * st.m;
      if (alpha < .01) continue;
      const len = Math.hypot(hx - tx, hy - ty);
      const thick = clamp(1.2 + near * 3, 1.3, 8) * (.85 + .3 * surge);
      if (len < 1.5) { stamp(ctx, glow('#cfe0ff', .2, 32), hx, hy, thick * 1.6, alpha); continue; }
      const L = len / .92, dxn = (hx - tx) / len, dyn = (hy - ty) / len, img = streak(st.ink);
      // The nearest streaks glow, as if the light spills over.
      if (near > .7) {
        const wide = thick * 3.2;
        ctx.globalAlpha = alpha * .22 * clamp(near - .7);
        ctx.setTransform(dxn * L * dpr, dyn * L * dpr, -dyn * wide * dpr, dxn * wide * dpr, tx * dpr, ty * dpr);
        ctx.drawImage(img, 0, 0, img.width - GAP, img.height, 0, -.5, 1, 1);
      }
      ctx.globalAlpha = alpha;
      ctx.setTransform(dxn * L * dpr, dyn * L * dpr, -dyn * thick * dpr, dxn * thick * dpr, tx * dpr, ty * dpr);
      ctx.drawImage(img, 0, 0, img.width - GAP, img.height, 0, -.5, 1, 1);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    // The tunnel's mouth: a soft white-blue glow, flaring as the drive surges.
    ctx.save();
    ctx.translate(vx, vy);
    const pulse = .85 + .15 * Math.sin(t * 1.7);
    stamp(ctx, glow('#6a5cff', .05), 0, 0, h * .9, (.22 + .3 * surge) * pulse);
    stamp(ctx, glow('#9fd2ff', .15), 0, 0, h * .32, (.35 + .4 * surge) * pulse);
    stamp(ctx, glow('#ffffff', .3), 0, 0, h * .07, .7 + .3 * surge);
    // A faint horizontal flare through it, as a lens would catch it.
    ctx.scale(1, .035);
    stamp(ctx, glow('#8fb8ff', .1), 0, 0, w * .9, (.18 + .3 * surge) * pulse);
    ctx.restore();
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
  },
};
export default warp;
