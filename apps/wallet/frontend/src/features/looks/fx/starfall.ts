// Starfall: a deep night sky with meteors. Hundreds of faint stars and a
// milky band, medium stars twinkling in warm and cool tints, a few bright ones
// with fine cross flares. Every few seconds a meteor streaks across at a
// shallow angle from one radiant, as in a real shower: a white-hot head, a
// long tapering tail, and a faint train that lingers after it burns out.
// Sometimes a smaller companion follows; now and then a fireball flares,
// throws off sparks and lights the sky.
import { stamp, type Fx } from './engine.ts';
import { clamp, glow, hump, smooth } from './kit.ts';
import { along, drawField, field, gap, hash, nameSpot, point, streak, type Field } from './_sky.ts';

type Meteor = {
  t0: number; dur: number;
  x: number; y: number; dx: number; dy: number; speed: number;
  tail: number; size: number; tint: string; glow: string;
  fire: boolean; flares: number[]; linger: number; id: number;
};
type State = { rand: () => number; field: Field; meteors: Meteor[]; next: number; made: number; sinceFire: number; rx: number; ry: number; k: number };

// Meteor colours: icy white, magnesium green, sodium gold.
const TINTS = [['#d4e2ff', '#9fb8ff'], ['#c4ffe2', '#7affc0'], ['#ffe6c4', '#ffb878']] as const;

const starfall: Fx<State> = {
  warm: 3,
  setup(box, rand) {
    const { w, h } = box;
    const sky = field(box, rand, { key: 'starfall', faint: 30, mid: 3.2, bright: .26, band: .8, from: 2.1, to: -.8, tint: 1, clear: nameSpot(box) });
    // The radiant: off the top right, so meteors fall leftwards at a shallow angle.
    const s: State = {
      rand, field: sky, meteors: [], next: 0, made: 0, sinceFire: 0,
      rx: w + h * (3 + rand()), ry: -h * (1.6 + .5 * rand()), k: clamp(Math.sqrt(w * h) / 427, .42, 1.25),
    };
    // Open mid-flow: one meteor's train still fading, another streaking now
    // (so the still frame for reduced motion shows one), the next soon after.
    const warm = starfall.warm!;
    launch(s, box, warm - 2.1, { big: 1, at: [.62, .18] });
    launch(s, box, warm - .42, { big: 1.15, at: [.86, .1] });
    s.next = warm + .9 + rand() * 1.4;
    return s;
  },
  draw(ctx, s, box, t) {
    // New meteors, one after another, at natural gaps.
    while (s.next < t + .05) {
      launch(s, box, s.next);
      s.next += gap(s.rand, 1, 2.7, 6.5);
    }
    s.meteors = s.meteors.filter(m => t < m.t0 + m.dur + m.linger);

    drawField(ctx, s.field, t);

    ctx.globalCompositeOperation = 'lighter';
    for (const m of s.meteors) if (t >= m.t0) meteor(ctx, m, t - m.t0, s.k, box.h);
    ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'source-over';
  },
};
export default starfall;

function launch(s: State, box: { w: number; h: number }, t0: number, o: { big?: number; at?: [number, number] } = {}) {
  const { w, h } = box, r = s.rand, k = s.k;
  s.made++; s.sinceFire++;
  const fire = !o.at && s.sinceFire > 4 && (r() < .18 || s.sinceFire > 11);
  if (fire) s.sinceFire = 0;
  const big = o.big ?? (fire ? 1 : .55 + .55 * r());
  // Mostly from the shower's radiant; one in five is a stray from elsewhere.
  const stray = !o.at && !fire && r() < .2;
  let x = 0, y = 0, dx = 0, dy = 0, travel = 0;
  for (let tries = 0; tries < 6; tries++) {
    x = o.at ? o.at[0] * w : w * (.3 + .72 * r());
    y = o.at ? o.at[1] * h : h * (.02 + .5 * r() * r());
    if (stray) {
      const a = (.14 + .36 * r()) * (r() < .5 ? 1 : -1), right = a < 0;
      dx = right ? Math.cos(a) : -Math.cos(a); dy = Math.abs(Math.sin(a));
      if (right) x = w * (.36 + .4 * r());
    } else {
      dx = x - s.rx; dy = y - s.ry;
      const l = Math.hypot(dx, dy), j = (r() - .5) * .07;
      dx /= l; dy /= l;
      [dx, dy] = [dx * Math.cos(j) - dy * Math.sin(j), dx * Math.sin(j) + dy * Math.cos(j)];
    }
    travel = (fire ? .5 : .28 + .2 * big) * w * (.85 + .3 * r());
    // Burn out inside the box, and keep the bright end of the streak off the name and avatar.
    const clear = nameSpot(box), ex = x + dx * travel, ey = y + dy * travel;
    if (o.at || ey < h * .9 && ex > w * .03 && ex < w * .97 && !clear(x + dx * travel * .7, y + dy * travel * .7) && !clear(ex, ey)) break;
  }
  const speed = (fire ? 230 : 440 + 260 * r()) * Math.sqrt(k) * (w > 500 ? 1 : .8);
  const [tint, halo] = fire ? ['#d8ffe6', '#ffb070'] : TINTS[r() < .5 ? 0 : r() < .6 ? 1 : 2]!;
  const m: Meteor = {
    t0, dur: travel / speed, x, y, dx, dy, speed, tail: travel * (fire ? .55 : .62), size: big * (fire ? 1.6 : 1),
    tint, glow: halo, fire, flares: fire ? [.42 + .12 * r(), .7 + .12 * r()] : r() < .3 ? [.6 + .25 * r()] : [],
    linger: fire ? 3.2 : 1.1 + .6 * big, id: s.made,
  };
  s.meteors.push(m);
  // Now and then a smaller companion follows close behind, almost parallel.
  if (!fire && !stray && r() < .28) {
    const side = r() < .5 ? 1 : -1, off = (16 + 22 * r()) * k * side;
    s.meteors.push({ ...m, t0: t0 + .12 + .4 * r(), x: x - dy * off + dx * 30 * (r() - .5), y: y + dx * off, dur: m.dur * .6,
      tail: m.tail * .55, size: m.size * .6, flares: [], linger: .8, id: ++s.made });
  }
}

// Brightness through a meteor's flight: fades in, swells, burns out quickly,
// with sudden flares on some.
function light(m: Meteor, u: number) {
  let b = smooth(0, .2, u) * (.72 + .28 * smooth(.15, .7, u)) * (1 - smooth(.8, 1, u));
  for (const f of m.flares) { const d = (u - f) / (m.fire ? .045 : .03); b *= 1 + (m.fire ? 1.5 : .8) * Math.exp(-d * d); }
  return b;
}

function meteor(ctx: CanvasRenderingContext2D, m: Meteor, age: number, k: number, h: number) {
  const u = Math.min(1, age / m.dur), ran = m.speed * Math.min(age, m.dur);
  const hx = m.x + m.dx * ran, hy = m.y + m.dy * ran;
  const b = age < m.dur ? light(m, u) : 0, after = Math.max(0, age - m.dur);
  const sz = m.size * k;

  // The train: a faint glow left along the path, widening as it fades.
  const train = (m.fire ? .5 : .28) * smooth(0, m.dur * .8, age) * Math.exp(-after / (m.linger * .38)) * m.size;
  if (train > .005) {
    const from = Math.max(0, ran - m.tail * (m.fire ? 1.4 : 1.15));
    along(ctx, streak(m.glow, .05), m.x + m.dx * from, m.y + m.dy * from, hx, hy, (5 + 6 * after) * sz, train);
  }
  // The tail: bright behind the head, tapering to nothing. Once the head
  // burns out it shrinks into its end and fades.
  const fade = age < m.dur ? b : Math.exp(-after / .16) * light(m, .82);
  if (fade > .004) {
    const grown = Math.min(ran, m.tail * (.35 + .65 * smooth(0, .6, u)));
    const back = age < m.dur ? grown : Math.max(0, grown - m.speed * .8 * after);
    const bx = hx - m.dx * back, by = hy - m.dy * back;
    along(ctx, streak(m.glow, .05), bx, by, hx, hy, 12 * sz, fade * .8);
    along(ctx, streak(m.tint, .3), bx, by, hx, hy, 3.8 * sz, Math.min(1, fade * 1.1));
  }
  if (b > .004) {
    // The head: a hot point in a soft glow.
    stamp(ctx, glow(m.glow, .08), hx, hy, 26 * sz * (.7 + .3 * b), .45 * b);
    stamp(ctx, point(m.tint), hx, hy, 22 * sz * (.75 + .35 * b), Math.min(1, b * 1.2));
    if (m.fire) {
      // A fireball lights the sky around it, more when it flares.
      stamp(ctx, glow('#ffd6a8', .02), hx, hy, h * 2.6, .07 * b);
      stamp(ctx, glow('#e8fff0', .1), hx, hy, 60 * sz, .3 * b);
    }
  }
  if (m.fire) sparks(ctx, m, age, sz);
}

// A fireball sheds glowing fragments that trail behind it and die out.
function sparks(ctx: CanvasRenderingContext2D, m: Meteor, age: number, sz: number) {
  for (let i = 0; i < 16; i++) {
    const born = m.dur * (.3 + .65 * hash(m.id, i, 1));
    const life = .45 + .5 * hash(m.id, i, 2), a = age - born;
    if (a < 0 || a > life) continue;
    const slow = 1 - (.35 + .3 * hash(m.id, i, 3)), side = (hash(m.id, i, 4) - .5) * 40;
    // Each fragment keeps going, slowing as the air takes it, drooping a little.
    const go = m.speed * slow * (1 - Math.exp(-a * 2.2)) / 2.2;
    const at = m.speed * born;
    const x = m.x + m.dx * (at + go) - m.dy * side * a, y = m.y + m.dy * (at + go) + m.dx * side * a + 14 * a * a;
    const glowing = (1 - a / life) * hump(clamp(a / life * 1.3 + .2)) * (.6 + .4 * hash(m.id, i, 5));
    stamp(ctx, point(hash(m.id, i, 6) < .5 ? '#ffc890' : '#ffe9b0'), x, y, 9 * sz, glowing);
    const back = 10 * sz * (1 - a / life);
    along(ctx, streak('#ffb070', .2), x - m.dx * back, y - m.dy * back, x, y, 2.4 * sz, glowing * .7);
  }
}
