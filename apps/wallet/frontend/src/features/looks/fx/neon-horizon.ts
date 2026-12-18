// Neon horizon: a synthwave sunset. A huge sun, gold at the top and hot pink
// below, sinks behind a range of distant mountains, its lower half cut into
// slices that slide slowly downwards, thin cloud drifting across its face.
// Neon light runs along the ridges, a glowing grid floor rolls towards you out
// of a hazy horizon and mirrors the sun, and faint stars hang in the purple
// sky above, now and then one falling.
import { GAP, sprite, stamp, type Fx } from './engine.ts';
import { clamp, count, glow, lerp, smooth, spark, TAU } from './kit.ts';

type Ridge = { xs: Float32Array; ys: Float32Array }; // ys: height above the horizon, as a share of the box height
type State = {
  horizon: number; sunX: number; sunY: number; sunR: number;
  far: Ridge; near: Ridge; key: string;
  stars: { x: number; y: number; r: number; tw: number; ph: number }[];
  gap: number; // grid line spacing across the floor at its near edge, px
  wisps: { y: number; len: number; tall: number; speed: number; x0: number }[];
  seed: number;
};

const SPEED = 1 / 1.1; // grid rows rolling past a second
const ROW = .32; // depth between grid rows
const SLICE = .15; // sun slices: spacing, in sun radii

/** A mountain range: seeded peaks (straight-ish slopes, roughened) between
 *  `from` and `to` across the box, scaled by `envelope`. Heights are a share
 *  of the box height. */
function range(rand: () => number, peaks: number, from: number, to: number, tall: [number, number], wide: [number, number], envelope: (x: number) => number): Ridge {
  const list = Array.from({ length: peaks }, (_, i) => ({
    c: lerp(from, to, (i + .2 + rand() * .6) / peaks), h: lerp(tall[0], tall[1], rand()), w: lerp(wide[0], wide[1], rand()),
  }));
  const n = 56, xs = new Float32Array(n + 1), ys = new Float32Array(n + 1);
  // Rough edges: small seeded jags, bigger on bigger slopes.
  const jag = new Float32Array(n + 1).map(() => rand() - .5);
  for (let i = 0; i <= n; i++) {
    const x = i / n;
    let y = 0;
    for (const p of list) y = Math.max(y, p.h * Math.max(0, 1 - Math.abs(x - p.c) / p.w) ** 1.15);
    xs[i] = x;
    ys[i] = Math.max(0, y * envelope(x) * (1 + .14 * jag[i]!));
  }
  return { xs, ys };
}

/** The sun's face: gold at the top to hot pink and magenta at the bottom. */
function sunFace() {
  return sprite('neon:sun', 320, 320, (ctx, w) => {
    const r = w / 2;
    const g = ctx.createLinearGradient(0, 0, 0, w);
    g.addColorStop(0, '#ffe066'); g.addColorStop(.22, '#ffc14d'); g.addColorStop(.45, '#ff8a4c');
    g.addColorStop(.66, '#ff4d7e'); g.addColorStop(.86, '#f2228f'); g.addColorStop(1, '#b8168f');
    ctx.fillStyle = g;
    ctx.beginPath(); ctx.arc(r, r, r - 1, 0, TAU); ctx.fill();
    // A soft brighter heart, so it glows rather than reads as a flat disc.
    ctx.globalCompositeOperation = 'lighter';
    const c = ctx.createRadialGradient(r, r * .6, 0, r, r * .6, r * .9);
    c.addColorStop(0, 'rgba(255,240,190,.22)'); c.addColorStop(1, 'rgba(255,200,150,0)');
    ctx.fillStyle = c;
    ctx.beginPath(); ctx.arc(r, r, r - 1, 0, TAU); ctx.fill();
  });
}

/** A thin streak of cloud: dark violet, its upper edge lit pink by the sun
 *  behind it, tapering away at both ends. */
function wisp() {
  return sprite('neon:wisp', 320, 40, (ctx, w, h) => {
    // Soft top and bottom edges: the same lens shape a few times, growing.
    for (const [grow, alpha] of [[1.5, .25], [1.2, .4], [1, .8]] as const) {
      ctx.beginPath();
      ctx.moveTo(0, h * .55);
      ctx.bezierCurveTo(w * .25, h * (.55 - .32 * grow), w * .6, h * (.55 - .36 * grow), w, h * .5);
      ctx.bezierCurveTo(w * .7, h * (.55 + .26 * grow), w * .3, h * (.55 + .3 * grow), 0, h * .55);
      const body = ctx.createLinearGradient(0, h * .1, 0, h * .9);
      body.addColorStop(0, 'rgba(255,110,190,1)'); body.addColorStop(.22, 'rgba(110,26,100,1)');
      body.addColorStop(.5, 'rgba(36,8,58,1)'); body.addColorStop(1, 'rgba(22,4,42,1)');
      ctx.globalAlpha = alpha; ctx.fillStyle = body; ctx.fill();
    }
    ctx.globalAlpha = 1;
    // Fade out towards the ends.
    ctx.globalCompositeOperation = 'destination-in';
    const ends = ctx.createLinearGradient(0, 0, w, 0);
    ends.addColorStop(0, 'rgba(0,0,0,0)'); ends.addColorStop(.3, '#000'); ends.addColorStop(.7, '#000'); ends.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = ends; ctx.fillRect(0, 0, w, h);
  });
}

/** Both mountain ranges with their neon ridges, painted once for this box. */
function mountains(s: State, box: { w: number; h: number; dpr: number }) {
  const { w, h, dpr } = box, top = s.horizon * .4, k = s.sunX / w;
  return sprite(s.key, w * dpr, (s.horizon - top + 2) * dpr, (ctx, sw) => {
    ctx.scale(sw / w, sw / w);
    ctx.translate(0, -top);
    // [ridge, body top colour, body bottom colour, neon colour, neon strength along the box]
    const layers: [Ridge, string, string, string, [number, number][]][] = [
      // Far range: hazier, lit hot pink by the sun.
      [s.far, 'rgba(70,20,100,.92)', 'rgba(26,6,50,.96)', '#ff4fd8', [[0, .3], [k - .3, .55], [k, 1], [k + .2, .6], [1, .4]]],
      // Near range: darker, with a cold cyan edge, only out at the sides.
      [s.near, 'rgba(22,5,44,.98)', 'rgba(8,1,20,.98)', '#3fe0ff', [[0, .75], [.28, .6], [.4, 0], [.8, 0], [.9, .7], [1, .8]]],
    ];
    for (const [rg, upper, lower, rim, strength] of layers) {
      const pts = (i: number) => [rg.xs[i]! * w, s.horizon - rg.ys[i]! * h] as const;
      const outline = () => {
        ctx.beginPath();
        for (let i = 0; i < rg.xs.length; i++) { const [x, y] = pts(i); if (i) ctx.lineTo(x, y); else ctx.moveTo(x, y); }
      };
      let peak = s.horizon;
      for (let i = 0; i < rg.xs.length; i++) peak = Math.min(peak, pts(i)[1]);
      // The body.
      outline();
      ctx.lineTo(w, s.horizon + 1); ctx.lineTo(0, s.horizon + 1); ctx.closePath();
      const body = ctx.createLinearGradient(0, peak, 0, s.horizon);
      body.addColorStop(0, upper); body.addColorStop(1, lower);
      ctx.fillStyle = body; ctx.fill();
      const along = ctx.createLinearGradient(0, 0, w, 0);
      const [r, g, b] = [parseInt(rim.slice(1, 3), 16), parseInt(rim.slice(3, 5), 16), parseInt(rim.slice(5, 7), 16)];
      for (const [at, a] of strength) along.addColorStop(clamp(at), `rgba(${r},${g},${b},${a})`);
      ctx.save();
      ctx.lineJoin = 'round';
      ctx.strokeStyle = along;
      // The neon light spilling down the faces just under the ridge.
      ctx.globalCompositeOperation = 'source-atop';
      outline();
      ctx.globalAlpha = .16; ctx.lineWidth = 14; ctx.stroke();
      ctx.globalAlpha = .22; ctx.lineWidth = 5; ctx.stroke();
      // The ridge itself: a soft glow, then a fine bright line.
      ctx.globalCompositeOperation = 'lighter';
      for (const [width, alpha] of [[6, .1], [2.4, .28], [.9, .95]] as const) {
        ctx.lineWidth = width; ctx.globalAlpha = alpha; ctx.stroke();
      }
      ctx.restore();
    }
  });
}

const neonHorizon: Fx<State> = {
  warm: 2,
  setup(box, rand) {
    const { w, h, dpr } = box;
    const horizon = Math.round(h * .62);
    const sunR = Math.min(h * .33, w * .15);
    // Right of centre; further right in a narrow box, clear of the name.
    const sunX = Math.max(w * .7, Math.min(w - sunR * 1.3, 300 + sunR)), sunY = horizon - sunR * .5;
    const k = sunX / w, sunHalf = sunR / w;
    // Mountains: a far range right across, low in front of the sun so it
    // shows, and a darker near range only out at the sides.
    const dip = (x: number) => .18 + .82 * smooth(sunHalf * .5, sunHalf * 1.7, Math.abs(x - k));
    const far = range(rand, Math.max(5, Math.round(w / 110)), -.05, 1.05, [.12, .28], [.07, .16],
      x => dip(x) * (.75 + .45 * smooth(.75, 1, x)));
    const near = range(rand, 4, -.08, 1.08, [.08, .18], [.06, .12],
      x => (1 - smooth(.2, .32, x)) + smooth(.86, .96, x) * 1.3);
    const stars = Array.from({ length: count(box, 3.2, 8, 70) }, () => ({
      x: rand() * w, y: Math.pow(rand(), 1.4) * horizon * .8, r: .35 + rand() * rand() * 1.1, tw: .5 + rand() * 2, ph: rand() * TAU,
    }));
    const key = `neon:mtn:${w}x${h}@${dpr}:${Math.floor(rand() * 1e9)}`;
    // Two or three thin streaks of cloud drifting across the sun.
    const wisps = [-.62, -.3, .02].slice(0, w > 400 ? 3 : 2).map((at, i) => ({
      y: sunY + sunR * (at + (rand() - .5) * .08), len: sunR * (2.4 + rand() * 1.6), tall: sunR * (.16 + .08 * rand()) * (i === 1 ? 1.25 : 1),
      speed: (3 + rand() * 4) * (i % 2 ? -1 : 1) * Math.max(.5, h / 240), x0: rand() * 1000,
    }));
    return { horizon, sunX, sunY, sunR, far, near, key, stars, gap: Math.max(30, w * .13), wisps, seed: rand() * 100 };
  },

  draw(ctx, s, box, t) {
    const { w, h } = box, hy = s.horizon, floor = h - hy;

    // Sky: deep indigo above, warming to purple at the horizon.
    const sky = ctx.createLinearGradient(0, 0, 0, hy);
    sky.addColorStop(0, 'rgba(10,3,28,.5)'); sky.addColorStop(.6, 'rgba(34,6,58,.42)'); sky.addColorStop(1, 'rgba(80,14,90,.5)');
    ctx.fillStyle = sky; ctx.fillRect(0, 0, w, hy);

    // Stars, faint and slowly twinkling, thinning towards the horizon.
    ctx.globalCompositeOperation = 'lighter';
    ctx.fillStyle = '#e8dcff';
    for (const st of s.stars) {
      const near = Math.hypot(st.x - s.sunX, st.y - s.sunY) < s.sunR * 1.5 ? .2 : 1;
      ctx.globalAlpha = (.25 + .6 * (.5 + .5 * Math.sin(t * st.tw + st.ph))) * (1 - st.y / hy) * near;
      ctx.beginPath(); ctx.arc(st.x, st.y, st.r, 0, TAU); ctx.fill();
    }

    // Now and then a shooting star streaks across the sky.
    for (let n = Math.floor(t / 5.5), k = n - 1; k <= n; k++) {
      const roll = (i: number) => { const v = Math.sin((k + s.seed) * 12.9898 + i * 78.233) * 43758.5453; return v - Math.floor(v); };
      const age = t - (k * 5.5 + roll(1) * 4), life = .75 + roll(2) * .3;
      if (age < 0 || age > life || roll(3) < .25) continue;
      const dir = roll(4) < .5 ? -1 : 1, ang = .32 + roll(5) * .3;
      const x0 = w * (.25 + roll(6) * .6), y0 = h * (.04 + roll(7) * .2), run = w * (.16 + roll(8) * .12);
      const p = age / life, ease = 1 - (1 - p) * (1 - p);
      const hx = x0 + dir * Math.cos(ang) * run * ease, hyy = y0 + Math.sin(ang) * run * ease;
      const tail = run * .35 * (1 - p * .5), tx = hx - dir * Math.cos(ang) * tail, ty = hyy - Math.sin(ang) * tail;
      const a = Math.sin(Math.PI * p);
      const trail = ctx.createLinearGradient(tx, ty, hx, hyy);
      trail.addColorStop(0, 'rgba(255,120,220,0)'); trail.addColorStop(1, `rgba(255,235,250,${.9 * a})`);
      ctx.strokeStyle = trail; ctx.lineWidth = 1.4; ctx.lineCap = 'round';
      ctx.globalAlpha = 1;
      ctx.beginPath(); ctx.moveTo(tx, ty); ctx.lineTo(hx, hyy); ctx.stroke();
      stamp(ctx, spark('#ff7ad9'), hx, hyy, 14, a);
    }

    // The sun's light in the sky.
    const { sunX, sunY, sunR } = s;
    const warm = glow('#ff3f8e', .04);
    ctx.globalAlpha = .55;
    ctx.drawImage(warm, 0, 0, warm.width - GAP, warm.height, sunX - sunR * 3.2, sunY - sunR * 2.6, sunR * 6.4, sunR * 5.2);
    const hot = glow('#ffb36b', .1);
    ctx.globalAlpha = .45;
    ctx.drawImage(hot, 0, 0, hot.width - GAP, hot.height, sunX - sunR * 1.8, sunY - sunR * 1.8, sunR * 3.6, sunR * 3.6);
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';

    // The sun, cut into slices below its middle: each gap opens wider as it
    // slides down, so new ones appear from nothing.
    ctx.save();
    ctx.beginPath();
    const top = sunY - sunR, slide = (t * .06) % SLICE;
    let y = top;
    for (let k = -1; k < 12; k++) {
      const u = -.3 + slide + k * SLICE; // gap centre, -1 (top) .. 1 (bottom)
      const gapH = clamp((u + .3) / .9) ** 1.15 * .15 * sunR;
      const gy = sunY + u * sunR;
      if (gy - gapH / 2 > y) { ctx.rect(sunX - sunR - 1, y, sunR * 2 + 2, gy - gapH / 2 - y); }
      y = Math.max(y, gy + gapH / 2);
    }
    if (y < hy) ctx.rect(sunX - sunR - 1, y, sunR * 2 + 2, hy - y);
    ctx.clip();
    const face = sunFace();
    ctx.drawImage(face, 0, 0, face.width - GAP, face.height, sunX - sunR, sunY - sunR, sunR * 2, sunR * 2);
    ctx.restore();

    // Haze rising off the horizon, over the sun's lower edge.
    ctx.globalCompositeOperation = 'lighter';
    const haze = ctx.createLinearGradient(0, hy - h * .3, 0, hy);
    haze.addColorStop(0, 'rgba(255,60,170,0)'); haze.addColorStop(.7, 'rgba(255,60,170,.1)'); haze.addColorStop(1, 'rgba(255,90,190,.28)');
    ctx.fillStyle = haze; ctx.fillRect(0, hy - h * .3, w, h * .3);

    // Cloud streaks in front of the sun, drifting slowly along.
    ctx.globalCompositeOperation = 'source-over';
    const cloud = wisp();
    for (const c of s.wisps) {
      const loop = w + c.len;
      const x = ((c.x0 + c.speed * t) % loop + loop) % loop - c.len;
      ctx.globalAlpha = 1;
      ctx.drawImage(cloud, 0, 0, cloud.width - GAP, cloud.height, x, c.y - c.tall / 2, c.len, c.tall);
    }

    // The mountains.
    const hills = mountains(s, box);
    const mTop = hy * .4;
    ctx.drawImage(hills, 0, 0, hills.width - GAP, hills.height, 0, mTop, w, hy - mTop + 2);

    // The floor: dark glass, with the sun's reflection running down it.
    const ground = ctx.createLinearGradient(0, hy, 0, h);
    ground.addColorStop(0, 'rgba(36,6,60,.9)'); ground.addColorStop(.35, 'rgba(14,2,32,.8)'); ground.addColorStop(1, 'rgba(6,0,16,.7)');
    ctx.fillStyle = ground; ctx.fillRect(0, hy, w, floor);
    // The sun's reflection on the floor, a long soft column.
    ctx.globalCompositeOperation = 'lighter';
    ctx.save();
    ctx.beginPath(); ctx.rect(0, hy, w, floor); ctx.clip();
    const shine = glow('#ff4fc0', .1);
    ctx.globalAlpha = .38;
    ctx.drawImage(shine, 0, 0, shine.width - GAP, shine.height, sunX - sunR * 1.5, hy - floor * 1.3, sunR * 3, floor * 2.6);
    ctx.restore();

    // The grid. Rows of the floor at depth z are K / z below the horizon;
    // they roll in from far away and pass under us.
    const K = floor * .97, roll = (t * SPEED) % 1;
    const grad = ctx.createLinearGradient(0, hy, 0, h);
    grad.addColorStop(0, '#ff4fd8'); grad.addColorStop(.5, '#cf5cff'); grad.addColorStop(1, '#6f9dff');
    ctx.strokeStyle = grad;
    // Across: a row every ROW of depth.
    for (let k = 0; k < 40; k++) {
      const z = .9 + (k + 1 - roll) * ROW;
      const d = K / z;
      if (d < 1) break;
      // Rows fade out as they crowd together near the horizon.
      const spacing = K * ROW / (z * z);
      const fade = smooth(1.5, 9, spacing);
      if (fade < .01) continue;
      const yy = hy + d;
      const wide = clamp(1.3 / z, .6, 1.2);
      ctx.beginPath(); ctx.moveTo(0, yy); ctx.lineTo(w, yy);
      ctx.globalAlpha = .16 * fade; ctx.lineWidth = wide * 4; ctx.stroke();
      ctx.globalAlpha = .75 * fade; ctx.lineWidth = wide; ctx.stroke();
    }
    // Along: lines running to the vanishing point under the sun, fading out
    // well before they crowd together there.
    const vx = sunX, gap = s.gap;
    const fadeIn = ctx.createLinearGradient(0, hy, 0, h);
    fadeIn.addColorStop(0, 'rgba(255,79,216,0)'); fadeIn.addColorStop(.12, 'rgba(255,79,216,0)');
    fadeIn.addColorStop(.4, 'rgba(230,92,255,.55)'); fadeIn.addColorStop(1, 'rgba(111,157,255,.95)');
    ctx.strokeStyle = fadeIn;
    ctx.beginPath();
    const span = Math.ceil(Math.max(vx, w - vx) / gap * 1.6) + 1;
    for (let m = -span; m <= span; m++) {
      ctx.moveTo(vx + m * gap * .04, hy + floor * .04); ctx.lineTo(vx + m * gap, h + 1);
    }
    ctx.globalAlpha = .16; ctx.lineWidth = 4; ctx.stroke();
    ctx.globalAlpha = .75; ctx.lineWidth = 1; ctx.stroke();

    // The horizon itself: a hot line with a glow either side, brightest under the sun.
    const line = ctx.createLinearGradient(0, 0, w, 0);
    const k = sunX / w;
    line.addColorStop(0, 'rgba(255,80,200,.25)'); line.addColorStop(clamp(k - .25), 'rgba(255,110,210,.6)');
    line.addColorStop(k, 'rgba(255,220,240,1)'); line.addColorStop(clamp(k + .2), 'rgba(255,110,210,.6)'); line.addColorStop(1, 'rgba(255,80,200,.3)');
    ctx.fillStyle = line;
    ctx.globalAlpha = 1; ctx.fillRect(0, hy - .6, w, 1.2);
    ctx.globalAlpha = .35; ctx.fillRect(0, hy - 2.5, w, 5);
    const band = glow('#ff4fc8', .05);
    ctx.save(); ctx.translate(lerp(w / 2, sunX, .6), hy); ctx.scale(1, .12);
    ctx.globalAlpha = .5 + .08 * Math.sin(t * .7);
    ctx.drawImage(band, 0, 0, band.width - GAP, band.height, -w * .8, -w * .8, w * 1.6, w * 1.6);
    ctx.restore();

    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
  },
};
export default neonHorizon;
