// Snowfall: a still, moonlit night of snow at three depths. Far away, fine
// specks drift down slowly; in the middle, soft flakes and a few crisp
// six-armed crystals that turn and flash as they catch the moon; up close, a
// handful of big flakes pass out of focus as soft discs. Every flake sways on
// its own rhythm, and now and then a gust sweeps across from one side, lifting
// and pushing the snow before it settles again.
import { sprite, stamp, type Box, type Fx } from './engine.ts';
import { clamp, count, noise1, noise2, smooth, TAU } from './kit.ts';

// What kind of flake: a far speck, a soft mid flake, a crystal, or a close, out-of-focus one.
const FAR = 0, SOFT = 1, CRYSTAL = 2, NEAR = 3;
type Flake = {
  kind: number;
  x: number; y: number; vx: number;
  /** Size across, CSS px. */
  size: number;
  /** How fast it falls through still air, px/s. */
  fall: number;
  /** How strongly the wind moves it on screen (closer moves more). */
  depth: number;
  /** Out of focus: drawn with the hazier sprite. */
  hazy: boolean;
  alpha: number;
  sway: number; swayRate: number; phase: number; seed: number;
  /** Crystals: turn in the plane, and the tilt that makes them flash. */
  turn: number; spin: number; tilt: number; tiltRate: number;
};
/** A gust of wind: when it starts at the left edge, how long it blows, and how hard (0..1). */
type Gust = { at: number; long: number; power: number };
type State = { flakes: Flake[]; rand: () => number; scale: number; edge: number; gusts: Gust[]; next: number; seed: number };

// Moonlit whites: cool, a touch of blue in the far snow.
const FAR_INK = '196,210,238', MID_INK = '238,244,255';

/** A soft round flake: a bright body with a faint cold halo. The body fills the middle 60%. */
function soft(ink: string, res: number, core = .32) {
  return sprite(`snow-soft:${ink}:${res}:${core}`, res, res, (ctx, w) => {
    const r = w / 2, g = ctx.createRadialGradient(r, r, 0, r, r, r);
    g.addColorStop(0, `rgba(${ink},1)`);
    g.addColorStop(core, `rgba(${ink},.92)`);
    g.addColorStop(.52, `rgba(${ink},.38)`);
    g.addColorStop(.72, `rgba(${ink},.09)`);
    g.addColorStop(1, `rgba(${ink},0)`);
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
  });
}

/** A close flake seen out of focus: a soft, even disc of light whose edge melts away. */
function bokeh(res: number) {
  return sprite(`snow-bokeh:${res}`, res, res, (ctx, w) => {
    const r = w / 2, g = ctx.createRadialGradient(r, r, 0, r, r, r);
    g.addColorStop(0, 'rgba(232,240,255,.62)');
    g.addColorStop(.42, 'rgba(228,238,255,.56)');
    g.addColorStop(.62, 'rgba(222,234,255,.4)');
    g.addColorStop(.78, 'rgba(214,228,255,.16)');
    g.addColorStop(.9, 'rgba(210,224,255,.04)');
    g.addColorStop(1, 'rgba(210,224,255,0)');
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
  });
}

/** A six-armed snow crystal: arms with side branches and a small hexagon plate, over a faint glow. */
function crystal(res: number) {
  return sprite(`snow-crystal:${res}`, res, res, (ctx, w) => {
    const r = w / 2, arm = r * .8, line = Math.max(1, w * .045);
    const g = ctx.createRadialGradient(r, r, 0, r, r, r);
    g.addColorStop(0, 'rgba(210,228,255,.42)'); g.addColorStop(.4, 'rgba(190,212,255,.12)'); g.addColorStop(1, 'rgba(190,212,255,0)');
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
    ctx.translate(r, r);
    ctx.lineCap = 'round'; ctx.lineJoin = 'round';
    ctx.strokeStyle = 'rgba(246,250,255,1)';
    for (let i = 0; i < 6; i++) {
      ctx.save();
      ctx.rotate(i * TAU / 6);
      ctx.lineWidth = line * 1.25;
      ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(0, -arm); ctx.stroke();
      // Side branches, shorter towards the tip, angled out at 60 degrees.
      ctx.lineWidth = line;
      for (const [at, long] of [[.34, .3], [.56, .25], [.76, .16]] as const) {
        const d = arm * at, l = arm * long;
        ctx.beginPath();
        ctx.moveTo(-l * .866, -d - l * .5); ctx.lineTo(0, -d); ctx.lineTo(l * .866, -d - l * .5);
        ctx.stroke();
      }
      ctx.restore();
    }
    // The plate in the middle.
    ctx.fillStyle = 'rgba(250,252,255,1)';
    ctx.beginPath();
    for (let i = 0; i < 6; i++) { const a = i * TAU / 6; ctx.lineTo(Math.sin(a) * arm * .17, -Math.cos(a) * arm * .17); }
    ctx.closePath(); ctx.fill();
  });
}

/** A small star glint, for the moment a crystal faces the moon. */
function glint(res: number) {
  return sprite(`snow-glint:${res}`, res, res, (ctx, w) => {
    const r = w / 2;
    let g = ctx.createRadialGradient(r, r, 0, r, r, r);
    g.addColorStop(0, 'rgba(255,255,255,1)'); g.addColorStop(.1, 'rgba(235,244,255,.8)');
    g.addColorStop(.3, 'rgba(170,200,255,.18)'); g.addColorStop(1, 'rgba(170,200,255,0)');
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
    ctx.translate(r, r);
    for (let i = 0; i < 4; i++) {
      ctx.rotate(TAU / 4);
      const long = i % 2 ? .62 : 1;
      g = ctx.createLinearGradient(0, 0, r * long, 0);
      g.addColorStop(0, 'rgba(255,255,255,.95)'); g.addColorStop(.3, 'rgba(200,220,255,.4)'); g.addColorStop(1, 'rgba(200,220,255,0)');
      ctx.fillStyle = g;
      ctx.beginPath(); ctx.moveTo(0, -w * .02); ctx.lineTo(r * long, 0); ctx.lineTo(0, w * .02); ctx.closePath(); ctx.fill();
    }
  });
}

/** The faint glow of moonlight in the air near the top. */
function moonlight() {
  return sprite('snow-moon', 64, 32, (ctx, w, h) => {
    const g = ctx.createRadialGradient(w * .72, -h * .2, 0, w * .72, -h * .2, w * .62);
    g.addColorStop(0, 'rgba(150,180,240,.5)'); g.addColorStop(.4, 'rgba(110,140,220,.2)'); g.addColorStop(1, 'rgba(90,120,200,0)');
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, h);
  });
}

function make(kind: number, box: Box, rand: () => number, scale: number): Flake {
  const r = rand, k = scale;
  const f: Flake = { kind, x: 0, y: 0, vx: 0, size: 0, fall: 0, depth: 0, hazy: false, alpha: 1, sway: 0, swayRate: 0, phase: r() * TAU, seed: r() * 100,
    turn: r() * TAU, spin: (r() < .5 ? -1 : 1) * (.15 + r() * .35), tilt: r() * TAU, tiltRate: .35 + r() * .5 };
  const near = r();
  if (kind === FAR) {
    f.size = (1.4 + near * 1.6) * k; f.fall = (9 + near * 8) * k; f.depth = .35 + near * .15;
    f.alpha = .4 + near * .35; f.sway = (2 + r() * 3) * k; f.swayRate = .5 + r() * .5;
  } else if (kind === SOFT) {
    // Spread through the middle distance: the closer, the bigger, faster and softer.
    const z = near * near;
    f.size = (3.2 + z * 6) * k; f.fall = (20 + z * 26) * k; f.depth = .7 + z * .6;
    f.alpha = .85 - z * .25; f.hazy = z > .45; f.sway = (5 + r() * 7) * k; f.swayRate = .45 + r() * .5;
  } else if (kind === CRYSTAL) {
    f.size = (12 + near * 7) * k; f.fall = (17 + near * 8) * k; f.depth = .75 + near * .2;
    f.alpha = 1; f.sway = (6 + r() * 6) * k; f.swayRate = .35 + r() * .35;
  } else {
    f.size = (22 + near * 22) * k; f.fall = (48 + near * 26) * k; f.depth = 1.5 + near * .6;
    f.alpha = .32 + near * .22; f.sway = (12 + r() * 12) * k; f.swayRate = .3 + r() * .3;
  }
  f.x = r() * box.w; f.y = r() * (box.h + f.size * 2) - f.size;
  return f;
}

/** How hard the wind gusts at x (0..1). A gust front sweeps in from the left at
 *  ~420 px/s, so it crosses a profile in about two seconds, then dies away. */
function gust(s: State, x: number, t: number) {
  let g = 0;
  for (const q of s.gusts) {
    const k = (t - x / (420 * s.scale) - q.at) / q.long;
    if (k > 0 && k < 1) g += q.power * smooth(0, .25, k) * (1 - smooth(.4, 1, k));
  }
  return Math.min(1, g);
}

const snowfall: Fx<State> = {
  warm: 6,
  setup(box, rand) {
    const scale = clamp(.45 + .55 * box.h / 240, .62, 1.1);
    // Smaller boxes draw everything smaller, so they need more of it for the same look.
    const fill = 1 / (scale * scale);
    const flakes: Flake[] = [];
    const add = (kind: number, n: number) => { for (let i = 0; i < n; i++) flakes.push(make(kind, box, rand, scale)); };
    add(FAR, count(box, 4.5 * fill, 16, 110));
    add(SOFT, count(box, 2 * fill, 8, 50));
    add(CRYSTAL, count(box, .4 * fill, 3, 9));
    add(NEAR, count(box, .28 * fill, 2, 6));
    // Far to near, so the close flakes pass in front.
    flakes.sort((a, b) => a.depth - b.depth);
    return { flakes, rand, scale, edge: 72 * scale, gusts: [], next: 2 + rand() * 9, seed: rand() * 50 };
  },
  update(s, box, t, dt) {
    const { w, h } = box, edge = s.edge;
    // Every 10 to 24 seconds, a gust.
    while (s.next < t + 1) {
      s.gusts.push({ at: s.next, long: 4 + s.rand() * 3, power: .55 + s.rand() * .45 });
      s.next += 10 + s.rand() * 14;
    }
    s.gusts = s.gusts.filter(q => q.at + q.long + w / (420 * s.scale) > t);
    // A light breeze that wanders a little.
    const breeze = 5 + 4 * noise1(s.seed + t * .06);
    for (const f of s.flakes) {
      const g = gust(s, f.x, t);
      // Breeze plus gust; closer flakes cross the screen faster.
      const wind = (breeze + 46 * g) * s.scale * f.depth;
      // Big flakes catch the wind more slowly than small ones.
      const ease = 1 - Math.exp(-dt * (f.kind === NEAR ? 1.4 : f.kind === FAR ? 3 : 2.2));
      f.vx += (wind - f.vx) * ease;
      f.x += f.vx * dt;
      // A gust lifts the snow a little, so it hangs before falling on.
      f.y += f.fall * (1 - .45 * g) * (.85 + .3 * noise1(f.seed + t * .25)) * dt;
      f.turn += f.spin * (1 + g) * dt;
      f.tilt += f.tiltRate * (1 + 1.5 * g) * dt;
      if (f.x > w + edge) f.x -= w + edge * 2;
      else if (f.x < -edge) f.x += w + edge * 2;
      // Gone below: back in above the top, somewhere new.
      if (f.y - f.size > h + 4) {
        f.y = -f.size - s.rand() * 16 * s.scale;
        f.x = s.rand() * (w + edge * 2) - edge;
        f.vx = (breeze + 46 * gust(s, f.x, t)) * s.scale * f.depth;
      }
    }
  },
  draw(ctx, s, box, t) {
    const { w, h, dpr } = box;
    // Moonlight in the air, very faint.
    ctx.globalCompositeOperation = 'lighter';
    ctx.globalAlpha = .55;
    ctx.drawImage(moonlight(), 0, 0, 64, 32, 0, 0, w, h);
    ctx.globalCompositeOperation = 'source-over';

    const res = (px: number) => Math.min(128, Math.ceil(px * dpr / 8) * 8);
    const far = soft(FAR_INK, 16), mid = soft(MID_INK, res(16)), hazy = soft(MID_INK, 32, .1), crys = crystal(res(22 * s.scale)), blur = bokeh(64), star = glint(48);
    for (const f of s.flakes) {
      // Each flake sways on its own, never quite repeating.
      const drift = Math.sin(t * f.swayRate + f.phase) * f.sway * (.6 + .4 * noise1(f.seed + t * .17));
      const x = f.x + drift, y = f.y + Math.sin(t * f.swayRate * 2 + f.phase) * f.sway * .12;
      // Snow in the moonlight, up and to the right, shines a little brighter.
      const moon = 1.12 - .35 * clamp(Math.hypot((x - w * .72) / w, (y + h * .2) / (h * 2.2)) * 1.6);
      // Far specks twinkle faintly as they turn.
      if (f.kind === FAR) stamp(ctx, far, x, y, f.size / .6, f.alpha * moon * (.82 + .18 * Math.sin(t * 1.7 + f.phase * 3)));
      else if (f.kind === SOFT) stamp(ctx, f.hazy ? hazy : mid, x, y, f.size / .6, f.alpha * moon);
      else if (f.kind === NEAR) {
        ctx.globalCompositeOperation = 'lighter';
        stamp(ctx, blur, x, y, f.size, f.alpha * moon * (.8 + .2 * noise2(f.seed, t * .3)));
        ctx.globalCompositeOperation = 'source-over';
      } else {
        // A crystal turns slowly and tips towards and away from us; seen
        // edge-on it narrows, and facing the moon it flashes.
        const face = Math.cos(f.tilt), narrow = .25 + .75 * Math.abs(face);
        const lit = .72 + .28 * Math.abs(face);
        ctx.save();
        ctx.translate(x, y); ctx.rotate(f.turn); ctx.scale(1, narrow); ctx.rotate(-f.turn * .3);
        stamp(ctx, crys, 0, 0, f.size * 1.25, f.alpha * lit * moon);
        ctx.restore();
        const flash = smooth(.92, 1, Math.abs(face)) * smooth(.3, .8, noise1(f.seed * 3 + t * .1) * .5 + .5);
        if (flash > .01) {
          ctx.globalCompositeOperation = 'lighter';
          stamp(ctx, star, x, y, f.size * 2.4, flash * .9);
          ctx.globalCompositeOperation = 'source-over';
        }
      }
    }
    ctx.globalAlpha = 1;
  },
};
export default snowfall;
