// Thunderstorm: heavy storm cloud rolls across the top of the box, slowly
// churning, the undersides of its lobes catching a cold light from below. Now and then
// it lights up from inside with sheet lightning, and every several seconds a
// forked bolt cracks down out of the cloud base: a faint leader feels its way
// down, then the channel blazes white-hot with a violet-blue glow and flickers
// as it restrikes, lighting the cloud from beneath, before its afterglow fades.
// Fine rain slants down through it all.
//
// The cloud is worked out on a coarse grid (a few CSS pixels a cell) and
// stretched over the box, which keeps it soft and cheap; the lightning's light
// is added cell by cell, so the cloud glows from within where it's thin.
import { GAP, seeded, sprite, type Fx } from './engine.ts';
import { clamp, count, glow, lerp, smooth } from './kit.ts';
import { field, show, tn, type Field } from './_elements.ts';

/** One lit channel of a bolt: points from its top down, and how bright it is. */
type Channel = { xs: Float32Array; ys: Float32Array; power: number };
type Bolt = {
  at: number; // when the leader sets off
  channels: Channel[];
  x: number; y: number; // where it leaves the cloud
  ex: number; ey: number; // where it hits
  pulses: [number, number][]; // return strokes: [seconds after `at`, brightness]
  end: number; // seconds after `at` when it has faded
};
type Sheet = { at: number; x: number; y: number; rx: number; ry: number; pulses: [number, number][]; end: number };
type Drop = { x: number; y: number; speed: number; len: number; layer: number };
type State = {
  sky: Field; cs: number; unit: number; seed: number;
  dens: Float32Array; mass: Float32Array; raw: Float32Array; light: Float32Array; gx: Float32Array; gy: Float32Array;
  bolts: Bolt[]; sheets: Sheet[]; nextBolt: number; nextSheet: number; luck: () => number; rand: () => number;
  drops: Drop[];
};

const LEAD = .085; // how long the leader takes to reach the ground
const WARM = 3; // seconds run before the first frame

// --- Lightning ------------------------------------------------------------------

/** A jagged line from a to b: its middle pushed aside at random, and again for
 *  each half, until the pieces are short. */
function jag(ax: number, ay: number, bx: number, by: number, rough: number, step: number, r: () => number) {
  let xs = [ax, bx], ys = [ay, by];
  for (let pass = 0; pass < 9; pass++) {
    const nx = [xs[0]!], ny = [ys[0]!];
    let longest = 0;
    for (let i = 1; i < xs.length; i++) {
      const x0 = xs[i - 1]!, y0 = ys[i - 1]!, x1 = xs[i]!, y1 = ys[i]!;
      const dx = x1 - x0, dy = y1 - y0, len = Math.hypot(dx, dy) || 1;
      longest = Math.max(longest, len);
      const push = (r() - .5) * len * rough;
      nx.push((x0 + x1) / 2 - dy / len * push, x1);
      ny.push((y0 + y1) / 2 + dx / len * push, y1);
    }
    xs = nx; ys = ny;
    if (longest / 2 < step) break;
  }
  return { xs: Float32Array.from(xs), ys: Float32Array.from(ys) };
}

function makeBolt(at: number, box: { w: number; h: number }, unit: number, r: () => number): Bolt {
  const { w, h } = box;
  // Out over the right side, clear of the avatar and name (which take up
  // more of a narrow box).
  const from = clamp(330 / w, .46, .64);
  const x = w * (from + r() * (.93 - from)), y = h * (.2 + r() * .1);
  const ex = clamp(x + (r() - .5) * w * .22, w * .3, w * 1.02), ey = h + 6;
  const main = jag(x, y, ex, ey, .55, 3 * unit, r);
  const channels: Channel[] = [{ ...main, power: 1 }];
  // Forks: off the upper part of the channel, angling away and dying out.
  const forks = 2 + Math.floor(r() * 4);
  for (let k = 0; k < forks; k++) {
    const from = Math.floor(main.xs.length * (.08 + r() * .6));
    const fx = main.xs[from]!, fy = main.ys[from]!;
    const side = r() < .5 ? -1 : 1, left = (ey - fy);
    const ang = Math.PI / 2 + side * (.35 + r() * .55);
    const len = left * (.25 + r() * .45);
    const fork = jag(fx, fy, fx + Math.cos(ang) * len, fy + Math.sin(ang) * len, .6, 2.5 * unit, r);
    channels.push({ ...fork, power: .3 + r() * .35 });
    // Now and then a fork forks again.
    if (r() < .45) {
      const from2 = Math.floor(fork.xs.length * (.25 + r() * .4));
      const gx = fork.xs[from2]!, gy = fork.ys[from2]!, ang2 = ang + (r() - .5) * 1.2, len2 = len * (.3 + r() * .3);
      channels.push({ ...jag(gx, gy, gx + Math.cos(ang2) * len2, gy + Math.sin(ang2) * len2, .6, 2.5 * unit, r), power: .18 + r() * .2 });
    }
  }
  // The main stroke, then a few restrikes down the same channel.
  const pulses: [number, number][] = [[LEAD, 1]];
  let when = LEAD;
  const more = 1 + Math.floor(r() * 3);
  for (let k = 0; k < more; k++) { when += .05 + r() * .1; pulses.push([when, .45 + r() * .5]); }
  return { at, channels, x, y, ex, ey, pulses, end: when + 1.1 };
}

function makeSheet(at: number, box: { w: number; h: number }, r: () => number): Sheet {
  const pulses: [number, number][] = [];
  let when = 0;
  const n = 2 + Math.floor(r() * 3);
  for (let k = 0; k < n; k++) { pulses.push([when, (.4 + r() * .6) * (k ? .8 : 1)]); when += .04 + r() * .14; }
  return { at, x: box.w * (.05 + r() * .9), y: box.h * (.08 + r() * .22), rx: box.w * (.1 + r() * .14), ry: box.h * (.14 + r() * .1), pulses, end: when + .5 };
}

/** Flash brightness at `s` seconds into a strike: sharp peaks that die away fast. */
function flash(pulses: [number, number][], s: number, fall: number) {
  let v = 0;
  for (const [at, peak] of pulses) if (s >= at) v += peak * Math.exp(-(s - at) / fall);
  return v;
}

// --- Rain -------------------------------------------------------------------------
const SLANT = .22; // sideways per unit down

function rainDrop(d: Drop, box: { w: number; h: number }, r: () => number, anywhere: boolean) {
  d.layer = r() < .45 ? 0 : r() < .7 ? 1 : 2;
  const near = d.layer / 2;
  d.speed = lerp(420, 900, near) * (.85 + r() * .3) * Math.max(.5, box.h / 240);
  d.len = lerp(7, 22, near) * (.8 + r() * .4) * Math.max(.5, box.h / 240);
  d.x = r() * (box.w + box.h * SLANT) - box.h * SLANT;
  d.y = anywhere ? r() * box.h : -d.len - r() * 30;
}

const storm: Fx<State> = {
  warm: WARM,
  setup(box, rand) {
    const { w, h } = box;
    // Designed on a 240 px tall header and scaled from there.
    const unit = Math.max(h, 90) / 240;
    const cs = Math.max(3.4, w / 210) / Math.sqrt(Math.max(.45, box.dense));
    const cols = Math.ceil(w / cs) + 1, rows = Math.ceil(h * .66 / cs) + 1;
    const sky = field(cols, rows);
    const luck = seeded(Math.floor(rand() * 2 ** 31));
    const drops: Drop[] = [];
    for (let i = 0, n = count(box, 7, 16, 150); i < n; i++) { const d = {} as Drop; rainDrop(d, box, rand, true); drops.push(d); }
    return {
      sky, cs, unit, seed: rand() * 20,
      dens: new Float32Array(cols * rows), mass: new Float32Array(cols * rows), raw: new Float32Array(cols * rows), light: new Float32Array(cols * rows),
      gx: new Float32Array(cols), gy: new Float32Array(rows),
      bolts: [], sheets: [], luck, rand, drops,
      // Something to see straight away: a flicker in the cloud, then a bolt.
      // With motion turned down, the one still frame catches a bolt glowing.
      nextSheet: WARM + .15, nextBolt: box.still ? WARM - .16 : WARM + .7 + luck() * .5,
    };
  },

  update(s, box, t, dt) {
    // Lightning on its own clock and dice, so it falls the same way on every screen.
    while (t >= s.nextBolt) {
      s.bolts.push(makeBolt(s.nextBolt, box, s.unit, s.luck));
      // Restless: sometimes two close together, sometimes a long lull.
      s.nextBolt += s.luck() < .2 ? 1.2 + s.luck() * 1.2 : 3.8 + s.luck() * 6;
    }
    while (t >= s.nextSheet) {
      s.sheets.push(makeSheet(s.nextSheet, box, s.luck));
      s.nextSheet += .7 + s.luck() * s.luck() * 4.5;
    }
    s.bolts = s.bolts.filter(b => t - b.at < b.end);
    s.sheets = s.sheets.filter(sh => t - sh.at < sh.end);
    for (const d of s.drops) {
      d.y += d.speed * dt; d.x += d.speed * SLANT * dt;
      if (d.y - d.len > box.h) rainDrop(d, box, s.rand, false);
    }
  },

  draw(ctx, s, box, t) {
    const { w, h } = box, { sky, cs, unit, dens, mass, raw, light, gx, gy } = s;
    const cols = sky.w, rows = sky.h, seed = s.seed;

    // How bright the lightning is right now.
    let strike = 0, after = 0;
    for (const b of s.bolts) {
      const k = t - b.at;
      strike = Math.max(strike, k < LEAD ? .12 * k / LEAD : flash(b.pulses, k, .05));
      if (k >= LEAD) after = Math.max(after, Math.exp(-(k - LEAD) / .4));
    }

    // A darker, colder sky up top.
    const dark = ctx.createLinearGradient(0, 0, 0, h * .75);
    dark.addColorStop(0, 'rgba(4,6,14,.62)'); dark.addColorStop(.5, 'rgba(6,8,18,.3)'); dark.addColorStop(1, 'rgba(6,8,18,0)');
    ctx.fillStyle = dark; ctx.fillRect(0, 0, w, h * .75);

    // Where the cloud base hangs: lower and higher along the box, with heavy
    // lobes sagging from it, all slowly changing.
    for (let i = 0; i < cols; i++) {
      const X = (i + .5) * cs / unit;
      gx[i] = 96 + 60 * (tn(X * .005 + seed, t * .02) - .5) + 32 * (tn(X * .02 - t * .025, t * .05 + seed) - .5);
    }
    // The cloud, cell by cell: how thick it is.
    for (let j = 0; j < rows; j++) {
      const Y = (j + .5) * cs / unit;
      for (let i = 0; i < cols; i++) {
        const X = (i + .5) * cs / unit, base = gx[i]!;
        // Billows: drifting along, rolling over each other.
        const wx = X - t * 7 + 50 * (tn(X * .004 - t * .01, Y * .007 + 3) - .5);
        const wy = Y + 26 * (tn(X * .007 + 11, Y * .012 + t * .03) - .5);
        const d = tn(wx * .0082, wy * .016 + seed) * .56
          + tn(wx * .021 - t * .012, wy * .038 + t * .02 + 7) * .3
          + tn(wx * .05 + t * .02, wy * .09 - t * .045 + 2) * .14;
        raw[j * cols + i] = d;
        // How solid it looks, and (looser, for the light) how much it hides.
        dens[j * cols + i] = clamp((base - Y) / 70 + (d - .5) * 2.4 + .15);
        mass[j * cols + i] = clamp((base - Y) / 150 + (d - .5) * 2.8 + .1);
      }
    }

    // Lightning's light, cell by cell: each flash is a soft oval of light
    // (worked out as a row times a column, which is cheap).
    light.fill(0);
    const lights: [number, number, number, number, number][] = [];
    for (const b of s.bolts) {
      const k = t - b.at, v = k < LEAD ? .3 * k / LEAD : flash(b.pulses, k, .06) * 1.7 + .35 * Math.exp(-(k - LEAD) / .3);
      lights.push([b.x, b.y + 10 * unit, w * .42, h * .42, v]);
    }
    for (const sh of s.sheets) lights.push([sh.x, sh.y, sh.rx, sh.ry, flash(sh.pulses, t - sh.at, .09) * 2.4]);
    for (const [lx, ly, rx, ry, v] of lights) {
      if (v < .01) continue;
      for (let i = 0; i < cols; i++) { const q = ((i + .5) * cs - lx) / rx; gx[i] = Math.exp(-q * q); }
      for (let j = 0; j < rows; j++) { const q = ((j + .5) * cs - ly) / ry; gy[j] = v * Math.exp(-q * q); }
      for (let j = 0; j < rows; j++) {
        const yv = gy[j]!;
        if (yv < .004) continue;
        for (let i = 0; i < cols; i++) light[j * cols + i]! += yv * gx[i]!;
      }
    }

    // Colour. Light reaches the cloud from below (the glow of the land under
    // a storm, and the lightning): a billow is lit where little cloud lies
    // between it and the open air beneath, so the undersides of the lobes
    // catch it and the heart of the cloud stays dark. Lightning glows through
    // wherever the cloud is thin.
    const px = sky.px, step = Math.max(1, Math.round(5 * unit / cs * 2));
    for (let j = 0; j < rows; j++) {
      for (let i = 0; i < cols; i++) {
        const c = j * cols + i, D = dens[c]!;
        const L = light[c]!;
        if (D <= .002 && L < .01) { px[c] = 0; continue; }
        // How much cloud lies below, a little to either side.
        let shade = 0;
        for (let k = 1; k <= 4; k++) {
          const jj = j + k * step;
          if (jj >= rows) break;
          const row = jj * cols, wgt = 1.2 - k * .2;
          shade += (mass[row + Math.min(cols - 1, i + k)]! + mass[row + Math.max(0, i - k)]!) * .5 * wgt;
        }
        const open = Math.exp(-shade * 1.1);
        const relief = clamp(.5 + (raw[c]! - (j > 0 ? raw[c - cols]! : raw[c]!)) * 4);
        const thick = smooth(.15, 1, D);
        const amb = open * (.55 + .45 * relief);
        let r = 10 + 8 * (1 - thick) + amb * 62, g = 12 + 9 * (1 - thick) + amb * 68, bl = 22 + 14 * (1 - thick) + amb * 96;
        const glowIn = L * (.3 + .7 * open) * (.35 + .65 * (1 - thick * .7)) * (.25 + .75 * smooth(0, .3, D));
        r += glowIn * 200; g += glowIn * 186; bl += glowIn * 255;
        const a = clamp(smooth(0, .6, D) * .95 + glowIn * .2);
        px[c] = ((a * 255) << 24 | (Math.min(255, bl) << 16) | (Math.min(255, g) << 8) | Math.min(255, r)) >>> 0;
      }
    }
    show(sky);
    ctx.imageSmoothingEnabled = true; ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(sky.canvas, 0, 0, cols * cs, rows * cs);

    ctx.globalCompositeOperation = 'lighter';
    // Bloom where the cloud lights up.
    const halo = glow('#8f86ff', .05);
    for (const [lx, ly, rx, ry, v] of lights) {
      if (v < .02) continue;
      ctx.globalAlpha = Math.min(1, v * .35);
      ctx.drawImage(halo, 0, 0, halo.width - GAP, halo.height, lx - rx * 1.6, ly - ry * 1.6, rx * 3.2, ry * 3.2);
    }

    // The bolts.
    for (const b of s.bolts) drawBolt(ctx, b, t - b.at, unit);

    // Rain, brighter in the lightning.
    const lit = Math.min(1, strike * .9 + after * .15);
    for (let layer = 0; layer < 3; layer++) {
      ctx.beginPath();
      for (const d of s.drops) {
        if (d.layer !== layer) continue;
        ctx.moveTo(d.x, d.y); ctx.lineTo(d.x - d.len * SLANT, d.y - d.len);
      }
      ctx.globalAlpha = [.05, .07, .085][layer]! * (1 + lit * 3);
      ctx.strokeStyle = '#b4c2ea';
      ctx.lineWidth = [.5, .7, .9][layer]! * Math.max(.7, unit);
      ctx.stroke();
    }

    // The whole sky blinks with a strike.
    if (strike > .02) {
      ctx.globalAlpha = Math.min(.5, strike * .16);
      ctx.fillStyle = '#9aa0ff';
      ctx.fillRect(0, 0, w, h);
    }
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
  },
};

/** A bolt `k` seconds into its strike: the leader feeling its way down, then
 *  the blazing channel and its fading afterglow. */
function drawBolt(ctx: CanvasRenderingContext2D, b: Bolt, k: number, unit: number) {
  const leader = k < LEAD;
  const reach = leader ? b.y + (b.ey - b.y) * smooth(0, 1, k / LEAD) : Infinity;
  const v = leader ? .3 : flash(b.pulses, k, .05);
  const glowV = leader ? .2 : Math.min(1.3, v) + .28 * Math.exp(-(k - LEAD) / .35);
  if (glowV < .01) return;
  ctx.lineJoin = 'round'; ctx.lineCap = 'round';
  // Wide violet glow out to a thin white-hot core.
  const passes: [string, number, number][] = [
    ['#4c3cff', 28, .035], ['#6a5cff', 13, .07], ['#8f84ff', 6, .18], ['#c6c0ff', 2.6, .5], ['#ffffff', 1.3, 1],
  ];
  for (const [color, width, alpha] of passes) {
    const core = color === '#ffffff';
    const level = core ? Math.min(1, v * 1.3 + (leader ? 0 : .5 * Math.exp(-(k - LEAD) / .18))) : glowV;
    if (level < .01) continue;
    ctx.strokeStyle = color;
    for (const ch of b.channels) {
      ctx.globalAlpha = Math.min(1, alpha * level * (core ? .4 + .6 * ch.power : ch.power));
      ctx.lineWidth = width * unit * (.45 + .55 * ch.power);
      ctx.beginPath();
      ctx.moveTo(ch.xs[0]!, ch.ys[0]!);
      for (let i = 1; i < ch.xs.length; i++) {
        if (ch.ys[i]! > reach) break;
        ctx.lineTo(ch.xs[i]!, ch.ys[i]!);
      }
      ctx.stroke();
    }
  }
  // Where it leaves the cloud and where it hits.
  if (!leader) {
    const hot = sprite('storm:hit', 64, 64, (c, s) => {
      const g = c.createRadialGradient(s / 2, s / 2, 0, s / 2, s / 2, s / 2);
      g.addColorStop(0, 'rgba(255,255,255,1)'); g.addColorStop(.12, 'rgba(210,205,255,.6)');
      g.addColorStop(.4, 'rgba(130,120,255,.15)'); g.addColorStop(1, 'rgba(90,80,255,0)');
      c.fillStyle = g; c.fillRect(0, 0, s, s);
    });
    const sz = 60 * unit;
    ctx.globalAlpha = Math.min(1, v * .8);
    ctx.drawImage(hot, 0, 0, hot.width - GAP, hot.height, b.x - sz, b.y - sz, sz * 2, sz * 2);
    ctx.drawImage(hot, 0, 0, hot.width - GAP, hot.height, b.ex - sz * .7, b.ey - sz * .7, sz * 1.4, sz * 1.4);
    // The air around the channel lit up: soft light down its length.
    const main = b.channels[0]!, n = main.xs.length, air = glow('#7a6cff', .05);
    ctx.globalAlpha = Math.min(1, glowV * .22);
    for (let i = 0; i < 6; i++) {
      const at = Math.floor((i + .5) / 6 * (n - 1));
      ctx.drawImage(air, 0, 0, air.width - GAP, air.height, main.xs[at]! - sz * .7, main.ys[at]! - sz * .7, sz * 1.4, sz * 1.4);
    }
  }
}

export default storm;
