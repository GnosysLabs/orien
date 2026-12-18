// Fireworks: rockets climb on a faint trail of sparks and burst into shells.
// Peonies with a second colour at the heart, glittering chrysanthemums, gold
// willows that droop long and slow, tilted rings and crossettes whose comets
// split into crosses. The stars slow in the air and fall, trail light behind
// them and crackle as they die; each burst lights the sky in its colour for a
// moment. Shells are spaced out in time and place, so they never pile up.
//
// Every spark follows a closed-form path (air drag and gravity), so a frame
// is worked out from the time alone: the same on every screen, and a still
// frame needs no history.
import { seeded, sprite, stamp, type Box, type Fx } from './engine.ts';
import { clamp, css, glow, rgb, smooth, spark } from './kit.ts';
import { along, gap, hash, nameSpot, pick, point, streak } from './_sky.ts';

type Kind = 'peony' | 'chrys' | 'willow' | 'ring' | 'crossette';
type Shell = {
  id: number; kind: Kind;
  launch: number; rise: number; t0: number; // burst time = launch + rise
  lx: number; x: number; y: number; R: number;
  k: number; g: number; life: number; trail: number;
  colors: [string, string];
  // Per spark: x and y speed, life, colour (0/1), and how fast it flickers.
  sparks: Float32Array; n: number;
};
type State = { rand: () => number; shells: Shell[]; next: number; made: number; R: number; dense: number; last: Kind | '' };

// Colours: a star's own colour and the warmer light of its trail.
const HUES = {
  gold: '#ffc96e', red: '#ff4f62', green: '#57ffa6', blue: '#5aa9ff', violet: '#b47dff',
  pink: '#ff73d2', silver: '#eef3ff', teal: '#4ff0dc', orange: '#ff8c42',
} as const;
type Hue = keyof typeof HUES;
const PAIRS: [Hue, Hue][] = [['red', 'gold'], ['blue', 'silver'], ['violet', 'green'], ['pink', 'teal'], ['green', 'gold'],
  ['teal', 'violet'], ['orange', 'blue'], ['silver', 'red'], ['gold', 'violet'], ['pink', 'silver']];
const STRIDE = 6;

const fireworks: Fx<State> = {
  warm: 3,
  setup(box, rand) {
    const R = clamp(Math.min(box.h * .4, box.w * .19), 20, 110);
    const s: State = { rand, shells: [], next: 0, made: 0, R, dense: box.dense, last: '' };
    // Open mid-show: a gold willow still drooping, a peony at full bloom (so the
    // still frame for reduced motion has one), and a rocket on its way up.
    const warm = fireworks.warm!;
    shell(s, box, warm - 1.5 - 1.1, { kind: 'willow', at: [.84, .36], size: 1 });
    shell(s, box, warm - .42 - 1, { kind: 'peony', at: [.6, .38], size: .95 });
    s.next = warm - .3;
    return s;
  },
  draw(ctx, s, box, t) {
    // Schedule rockets ahead, one after another at natural gaps.
    while (s.next < t + .1) {
      // Never more than three bright shells at once: wait for the sky to clear a little.
      const busy = s.shells.filter(o => o.t0 > s.next + 1.1 - 1.4).length;
      if (busy >= 3) { s.next += .35; continue; }
      shell(s, box, s.next);
      // Now and then two go up together.
      if (busy < 2 && s.rand() < .12) shell(s, box, s.next + .08 + .2 * s.rand());
      s.next += gap(s.rand, .4, 1, 2.2);
    }
    s.shells = s.shells.filter(sh => t < sh.t0 + sh.life * 1.35 + 1);

    ctx.globalCompositeOperation = 'lighter';
    for (const sh of s.shells) if (t >= sh.t0) sky(ctx, sh, t - sh.t0, box);
    for (const sh of s.shells) {
      if (t < sh.launch) continue;
      if (t < sh.t0 + .25) rocket(ctx, sh, t - sh.launch, box);
      if (t >= sh.t0) burst(ctx, sh, t - sh.t0);
    }
    ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'source-over';
  },
};
export default fireworks;

// --- The show ------------------------------------------------------------------

function shell(s: State, box: Box, launch: number, o: { kind?: Kind; at?: [number, number]; size?: number } = {}) {
  const { w, h } = box, r = s.rand, id = ++s.made;
  // Pick the kind, never the same special one twice running.
  let kind: Kind = o.kind ?? 'peony';
  if (!o.kind) {
    const k = r();
    kind = k < .26 ? 'peony' : k < .48 ? 'chrys' : k < .64 ? 'willow' : k < .8 ? 'ring' : 'crossette';
    if (kind === s.last && kind !== 'peony') kind = 'peony';
  }
  s.last = kind;
  const rise = .95 + .35 * r(), t0 = launch + rise;
  let size = o.size ?? (.78 + .36 * r());
  if (kind === 'willow') size = Math.max(size, .9);
  // Where it bursts: the best of a few spots, far from the shells still in the
  // sky then, mostly clear of the avatar and name.
  let x = 0, y = 0;
  if (o.at) { x = o.at[0] * w; y = o.at[1] * h; }
  else {
    const clear = nameSpot(box), others = s.shells.filter(sh => sh.t0 > t0 - sh.life * .9 && sh.t0 < t0 + 1);
    let best = -1;
    for (let c = 0; c < 6; c++) {
      // Now and then a small one high above the name; mostly to its right.
      const left = r() < .08, cx = left ? w * (.08 + .24 * r()) : w * (.42 + .52 * r());
      const cy = h * (left ? .1 + .08 * r() : .22 + .26 * r());
      let room = Math.min(w, h * 3);
      for (const sh of others) room = Math.min(room, Math.hypot(sh.x - cx, (sh.y - cy) * 1.3) - sh.R * .4);
      if (clear(cx, cy)) room *= .3;
      if (room > best) { best = room; x = cx; y = cy; }
    }
    // A shell near the name or crowded by others bursts smaller.
    if (x < w * .36) size *= .5;
    size *= clamp(best / (s.R * 2.2), .62, 1);
  }
  const R = s.R * size;
  const rand = seeded(id * 7919 + 13);
  const hues = pick(r, PAIRS);
  const sh: Shell = {
    id, kind, launch, rise, t0, lx: x + (r() - .5) * w * .08, x, y, R, k: 2.4, g: R * .5, life: 2, trail: .16,
    colors: [HUES[hues[0]], HUES[hues[1]]], sparks: new Float32Array(0), n: 0,
  };
  // How many stars: fewer in small boxes, and in the shop grid.
  const many = clamp(Math.round(74 * Math.sqrt(size) * Math.sqrt(R / 96) * (.5 + .5 * s.dense)), 20, 100);
  const list: number[] = [];
  const add = (vx: number, vy: number, life: number, c: number, flick = rand()) => list.push(vx, vy, life, c, flick, rand());
  // A direction on a sphere, seen from the front: stars bunch toward the rim.
  const sphere = (speed: number, n: number, c: number, life: number, spread = .05) => {
    for (let i = 0; i < n; i++) {
      const z = 1 - 2 * (i + .5) / n, a = i * 2.39996 + rand() * .3, q = Math.sqrt(1 - z * z);
      const v = speed * (1 + (rand() - .5) * spread * 2);
      add(Math.cos(a) * q * v, Math.sin(a) * q * v, life * (.82 + .3 * rand()), c);
    }
  };
  switch (kind) {
    case 'peony': // Two colours: a big sphere and a smaller heart (pistil) inside it.
      sh.life = 1.9; sh.trail = .14;
      sphere(R * sh.k, many, 0, sh.life);
      sphere(R * sh.k * .46, Math.round(many * .38), 1, sh.life * .85, .08);
      break;
    case 'chrys': // Long glittering spark trails, then a crackle.
      sh.life = 2.3; sh.trail = .38; sh.k = 2.1; sh.g = R * .55;
      sh.colors = [HUES[pick(r, ['silver', 'gold', 'blue', 'teal', 'pink'] as Hue[])], HUES.gold];
      sphere(R * sh.k, many, 0, sh.life);
      break;
    case 'willow': // Gold that hangs and droops, with long slow trails.
      sh.life = 3.6; sh.trail = .72; sh.k = 1.5; sh.g = R * 1.05;
      sh.colors = ['#ffd58a', '#ff9a3c'];
      sphere(R * sh.k * .95, Math.round(many * .85), 0, sh.life, .08);
      break;
    case 'ring': { // A ring tipped toward us, with a few stars at its heart.
      sh.life = 1.8; sh.trail = .13;
      const tilt = .25 + .55 * rand(), turn = (rand() - .5) * 1.2, n = Math.round(many * .6);
      for (let i = 0; i < n; i++) {
        const a = i / n * Math.PI * 2, ex = Math.cos(a), ey = Math.sin(a) * tilt, v = R * sh.k * (1 + (rand() - .5) * .04);
        add((ex * Math.cos(turn) - ey * Math.sin(turn)) * v, (ex * Math.sin(turn) + ey * Math.cos(turn)) * v, sh.life * (.9 + .2 * rand()), 0);
      }
      sphere(R * sh.k * .22, Math.round(many * .14), 1, sh.life * .7, .2);
      break;
    }
    case 'crossette': // A few comets that each split into a cross.
      sh.life = 1.9; sh.trail = .3; sh.k = 1.9; sh.g = R * .55;
      sh.colors = rand() < .5 ? [HUES.gold, '#ffe6b0'] : [HUES.silver, '#cfe0ff'];
      for (let i = 0, n = 8 + Math.round(rand() * 2); i < n; i++) {
        const a = (i + rand() * .5) / n * Math.PI * 2, v = R * sh.k * .62;
        add(Math.cos(a) * v, Math.sin(a) * v * .9, .55 + .1 * rand(), 0);
      }
      break;
  }
  sh.sparks = new Float32Array(list); sh.n = list.length / STRIDE;
  s.shells.push(sh);
  s.shells.sort((a, b) => a.t0 - b.t0);
}

// --- Physics ---------------------------------------------------------------------
// With drag k and gravity g, a star that sets off at speed (vx, vy) is, `a`
// seconds later, at x + vx·E and y + vy·E + g/k·(a − E), where E = (1 − e^(−k·a))/k.
const E = (k: number, a: number) => (1 - Math.exp(-k * a)) / k;
const P = { x: 0, y: 0 };
function at(sh: Shell, vx: number, vy: number, a: number, x = sh.x, y = sh.y, k = sh.k) {
  a = Math.max(0, a);
  const e = E(k, a);
  P.x = x + vx * e; P.y = y + vy * e + sh.g / k * (a - e);
  return P;
}

// --- Drawing ---------------------------------------------------------------------

// A trail sprite whose light runs from half strength (left) to full (right),
// for joining up into long curved trails.
function ramp(color: string) {
  return sprite('fw-ramp:' + color, 64, 16, (ctx, w, h) => {
    const c = rgb(color);
    for (let x = 0; x < w; x++) {
      const a = .5 + .5 * (x + .5) / w, g = ctx.createLinearGradient(0, 0, 0, h);
      g.addColorStop(0, css(c, 0)); g.addColorStop(.3, css(c, a * .25)); g.addColorStop(.5, css(c, a)); g.addColorStop(.7, css(c, a * .25)); g.addColorStop(1, css(c, 0));
      ctx.fillStyle = g; ctx.fillRect(x, 0, 1, h);
    }
  });
}

// The burst lights the sky: a quick hot flash, then a soft glow in its colour.
function sky(ctx: CanvasRenderingContext2D, sh: Shell, a: number, box: Box) {
  const flash = Math.exp(-a / .045), wash = Math.exp(-a / .4) * smooth(0, .05, a) * (1 - smooth(.6, 1.1, a));
  const pale = sh.colors[0] === HUES.silver;
  stamp(ctx, glow('#fff4e0', .05), sh.x, sh.y, sh.R * (.4 + 1.5 * a), (pale ? .25 : .4) * flash);
  stamp(ctx, glow(pale ? '#9fb4ff' : sh.colors[0], .02), sh.x, sh.y, Math.min(box.h * 1.6, sh.R * 4.6), (pale ? .08 : .17) * wash);
  // The shell's own haze, drifting down with it.
  const life = clamp(1 - a / (sh.life * .9));
  if (life > 0) {
    const d = at(sh, 0, 0, a);
    stamp(ctx, glow(pale ? '#b8c8ff' : sh.colors[0], .1), d.x, d.y, sh.R * 2.4, (pale ? .11 : .22) * life * life * smooth(0, .1, a));
  }
}

function rocket(ctx: CanvasRenderingContext2D, sh: Shell, a: number, box: Box) {
  // It climbs fast and slows near the top, wavering a little.
  const pos = (u: number) => {
    u = clamp(u);
    const e = 1 - (1 - u) * (1 - u);
    P.x = sh.lx + (sh.x - sh.lx) * e + Math.sin(u * 9 + sh.id) * 1.2 * (1 - u);
    P.y = box.h + 8 + (sh.y - box.h - 8) * e;
    return P;
  };
  const u = a / sh.rise, fade = 1 - smooth(1, 1 + .25 / sh.rise, u);
  if (fade <= 0) return;
  const head = { ...pos(u) }, tail = pos(u - .16);
  along(ctx, streak('#ffb35c', .2), tail.x, tail.y, head.x, head.y, 3.4, .75 * fade);
  if (u < 1) stamp(ctx, spark('#ffcf88'), head.x, head.y, 10, fade);
  // Sparks shed on the way up, falling and dying behind it.
  for (let i = 0; i < 14; i++) {
    const born = (Math.floor(a / .045) - i) * .045, age = a - born;
    if (born < 0 || age > .5 || born > sh.rise) continue;
    const j = Math.round(born / .045), hx = hash(sh.id, j, 1), hy = hash(sh.id, j, 2);
    const p = pos(born / sh.rise);
    const x = p.x + (hx - .5) * 26 * age, y = p.y + 18 * age + 60 * age * age + (hy - .5) * 10 * age;
    stamp(ctx, point(hy < .5 ? '#ffc070' : '#ffe2a8'), x, y, 5, (1 - age / .5) * .7 * (.5 + hx * .5));
  }
}

function burst(ctx: CanvasRenderingContext2D, sh: Shell, a: number) {
  const f = sh.sparks, k = sh.k, scale = clamp(sh.R / 70, .4, 1.3);
  const head = 12 * Math.sqrt(scale), thick = 3.6 * Math.sqrt(scale);
  // The whole shell's light: a quick swell, then the stars burn on.
  const swell = smooth(0, .08, a) * smooth(0, .08, a);
  for (let i = 0; i < sh.n; i++) {
    const o = i * STRIDE, vx = f[o]!, vy = f[o + 1]!, life = f[o + 2]!, c = sh.colors[f[o + 3]! as 0 | 1], flick = f[o + 4]!;
    if (sh.kind === 'crossette' && a > life) {
      // Split: four smaller stars fly apart in a cross from where the comet was.
      const p = at(sh, vx, vy, life), m = Math.exp(-k * life), turn = Math.atan2(vy, vx) + Math.PI / 4;
      const px = p.x, py = p.y, pvx = vx * m, pvy = vy * m + sh.g / k * (1 - m);
      for (let q = 0; q < 4; q++) {
        const ang = turn + q * Math.PI / 2, sp = sh.R * 1.9 * .5;
        piece(ctx, sh, px, py, pvx * .5 + Math.cos(ang) * sp, pvy * .5 + Math.sin(ang) * sp, a - life, .75 + .2 * f[o + 5]!, k, c, flick + q * .17, head * .8, thick * .75, 1, i * 4 + q);
      }
      continue;
    }
    // A crossette's comets burn full until they split.
    const comet = sh.kind === 'crossette';
    piece(ctx, sh, sh.x, sh.y, vx, vy, a, comet ? life + 1 : life, k, c, flick, comet ? head * 1.4 : head, comet ? thick * 1.4 : thick, swell, i, comet ? life : 0);
  }
}

// One star: its trail, its head, and its crackle as it dies.
function piece(ctx: CanvasRenderingContext2D, sh: Shell, x0: number, y0: number, vx: number, vy: number, a: number, life: number,
  k: number, color: string, flick: number, head: number, thick: number, swell: number, i: number, until = 0) {
  if (a < 0 || a > life || until && a > until) return;
  const u = a / life;
  // Bright from the start, dimming late; glittering kinds strobe at the end.
  let b = swell * (1 - smooth(.62, 1, u)) * (.85 + .15 * Math.cos(a * 9 + flick * 6));
  const crackle = until ? 0 : sh.kind === 'chrys' || sh.kind === 'willow' || sh.kind === 'crossette' ? smooth(.45, .7, u) : smooth(.72, .9, u) * .6;
  let glint = 0;
  if (crackle > 0) {
    const on = hash(sh.id * 131 + i, Math.floor(a * 22 + flick * 7), 3);
    glint = on > .72 ? crackle * (on - .72) / .28 : 0;
    b *= 1 - crackle * .55;
  }
  const p = at(sh, vx, vy, a, x0, y0, k), hx = p.x, hy = p.y;
  // Trails stay visible as stars slow: the light lingers longer behind them.
  const T = Math.min(sh.trail * (1 + 1.3 * u), a);
  if (sh.kind === 'willow') {
    // Long drooping trails, in three joined pieces so they bend.
    let px = hx, py = hy, alpha = b * .75;
    for (let j = 1; j <= 3; j++) {
      const q = at(sh, vx, vy, a - T * j / 3, x0, y0, k);
      if (j < 3) along(ctx, ramp('#ff9a3c'), q.x, q.y, px, py, thick * 1.5, alpha);
      else along(ctx, streak('#ff9a3c', 0), q.x, q.y, px, py, thick * 1.5, alpha * 1.6);
      px = q.x; py = q.y; alpha *= .5;
    }
    stamp(ctx, point('#ffd58a'), hx, hy, head * .8, b * .9);
  } else {
    const q = at(sh, vx, vy, a - T, x0, y0, k);
    const tint = sh.kind === 'chrys' ? '#ffb45c' : color;
    along(ctx, streak(tint, .12), q.x, q.y, hx, hy, thick * (sh.kind === 'chrys' ? 1.1 : 1), b * (sh.kind === 'chrys' ? .85 : 1));
    stamp(ctx, spark(color), hx, hy, head, b);
    // White-hot for a moment as it bursts.
    if (a < .16) stamp(ctx, point('#ffffff'), hx, hy, head * .9, (1 - a / .16) * swell * .6);
    if (sh.kind === 'chrys' && b > .05) {
      // Glitter sparkling along the trail.
      const g = hash(sh.id + i, Math.floor(a * 15), 9);
      if (g > .5) { const m = at(sh, vx, vy, a - T * (g - .5) * 2, x0, y0, k); stamp(ctx, point('#fff2d0'), m.x, m.y, head * .55, b * .9); }
    }
  }
  if (glint > 0) stamp(ctx, point('#fffaf0'), hx, hy, head * 1.2, glint);
}
