// Ray shower: Orien rays, the brand's little star-suns, falling gently
// through warm light. Each has a white-hot heart, a golden-peach body and
// glow, and fine light spikes tipped with pearl colours. They fall at three
// depths: far ones small and sharp, near ones big, soft and out of focus.
// They spin slowly and tumble as they fall; when one turns its face to the
// light it glints. The near ones leave faint glitter behind them, and a soft
// warm glow comes down from above.
//
// Everything is worked out from the time alone, so it is the same on every
// screen and a still frame needs nothing before it.
import { GAP, sprite, stamp, type Fx } from './engine.ts';
import { clamp, css, glow, noise1, rgb, smooth } from './kit.ts';
import { hash, point } from './_sky.ts';

type Ray = {
  layer: 0 | 1 | 2; slot: number; slots: number; size: number; speed: number; y0: number; seed: number;
  spin: number; turn: number; sway: number; eight: boolean; pearl: string; light: number;
};
type State = { rays: Ray[]; w: number; h: number; k: number; margin: number };

const PEARL = ['#f4b6d4', '#b8c7ff', '#d3b6ff', '#a6ead6', '#f9dda4'] as const;

// --- Sprites -------------------------------------------------------------------

// The ray's star, drawn like the Orien emblem: four points curving in to a
// full middle, the top and bottom points longer than the sides.
function star(ctx: CanvasRenderingContext2D, long: number, side: number) {
  const k = long / 17, sx = side / 12;
  ctx.beginPath();
  ctx.moveTo(0, -17 * k);
  ctx.bezierCurveTo(1.9 * sx, -6.1 * k, 3.9 * sx, -3.1 * k, 12 * sx, 0);
  ctx.bezierCurveTo(3.9 * sx, 2.6 * k, 2 * sx, 6 * k, 0, 16 * k);
  ctx.bezierCurveTo(-2 * sx, 6 * k, -4 * sx, 2.6 * k, -12 * sx, 0);
  ctx.bezierCurveTo(-4 * sx, -3.1 * k, -1.9 * sx, -6.1 * k, 0, -17 * k);
  ctx.closePath();
}

// A ray: warm glow, fine light spikes tipped with pearl, a golden body cut in
// facets, short diagonal points on the eight-point kind, and a white-hot heart.
function raySprite(eight: boolean) {
  return sprite('ray-shower:ray:' + eight, 128, 128, (ctx, w) => {
    const r = w / 2;
    ctx.translate(r, r);
    let g = ctx.createRadialGradient(0, 0, 0, 0, 0, r);
    g.addColorStop(0, 'rgba(255,206,130,.7)'); g.addColorStop(.16, 'rgba(255,180,105,.3)'); g.addColorStop(.38, 'rgba(255,160,110,.08)'); g.addColorStop(1, 'rgba(255,160,110,0)');
    ctx.fillStyle = g; ctx.fillRect(-r, -r, w, w);
    ctx.globalCompositeOperation = 'lighter';
    const tips = ['#f4b6d4', '#b8c7ff', '#a6ead6', '#d3b6ff'];
    for (let i = 0; i < 4; i++) {
      ctx.save(); ctx.rotate(i * Math.PI / 2);
      const c = rgb(tips[i]!);
      g = ctx.createLinearGradient(0, 0, 0, -r);
      g.addColorStop(0, 'rgba(255,255,255,1)'); g.addColorStop(.4, 'rgba(255,236,200,.6)'); g.addColorStop(.72, css(c, .4)); g.addColorStop(1, css(c, 0));
      ctx.fillStyle = g;
      ctx.beginPath(); ctx.moveTo(-1.3, 0); ctx.lineTo(0, -r); ctx.lineTo(1.3, 0); ctx.closePath(); ctx.fill();
      ctx.restore();
    }
    ctx.globalCompositeOperation = 'source-over';
    if (eight) {
      ctx.save(); ctx.rotate(Math.PI / 4);
      star(ctx, r * .3, r * .21);
      g = ctx.createRadialGradient(0, 0, 0, 0, 0, r * .3);
      g.addColorStop(0, '#fff2cc'); g.addColorStop(1, '#ff9c55');
      ctx.fillStyle = g; ctx.fill();
      ctx.restore();
    }
    star(ctx, r * .5, r * .36);
    g = ctx.createRadialGradient(0, 0, 0, 0, 0, r * .5);
    g.addColorStop(0, '#fffbe6'); g.addColorStop(.22, '#ffeaa6'); g.addColorStop(.55, '#ffc35e'); g.addColorStop(1, '#ff9440');
    ctx.fillStyle = g; ctx.fill();
    // Two facets a shade deeper, as on the emblem.
    ctx.save(); ctx.clip();
    ctx.fillStyle = 'rgba(255,120,40,.3)';
    ctx.fillRect(0, 0, r, r); ctx.fillRect(-r, -r, r, r);
    ctx.restore();
    // White-hot heart.
    star(ctx, r * .27, r * .19);
    ctx.fillStyle = '#fff9e0'; ctx.fill();
    g = ctx.createRadialGradient(0, 0, 0, 0, 0, r * .22);
    g.addColorStop(0, 'rgba(255,255,255,1)'); g.addColorStop(.5, 'rgba(255,255,255,.5)'); g.addColorStop(1, 'rgba(255,255,255,0)');
    ctx.fillStyle = g; ctx.fillRect(-r * .22, -r * .22, r * .44, r * .44);
  });
}

// The same ray out of focus, for the near ones: a disc of warm light with a
// brighter pearl rim, like a lens's bokeh, and a soft star inside.
function bokehSprite(pearl: string) {
  return sprite('ray-shower:bokeh:' + pearl, 96, 96, (ctx, w) => {
    const r = w / 2, c = rgb(pearl), warm = rgb('#ffd9b8');
    ctx.translate(r, r);
    // A pearl-tinted disc, warm toward the middle, its rim a little brighter.
    const g = ctx.createRadialGradient(0, 0, 0, 0, 0, r);
    g.addColorStop(0, css(warm, .5)); g.addColorStop(.25, css(warm, .36)); g.addColorStop(.38, css(c, .36)); g.addColorStop(.45, css(c, .56));
    g.addColorStop(.5, css(c, .22)); g.addColorStop(.58, css(c, .05)); g.addColorStop(.8, css(c, .02)); g.addColorStop(1, css(c, 0));
    ctx.fillStyle = g; ctx.fillRect(-r, -r, w, w);
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    ctx.shadowColor = 'rgba(255,226,180,.8)'; ctx.shadowBlur = r * .2; ctx.shadowOffsetX = w * 4;
    ctx.translate(-w * 4, 0);
    star(ctx, r * .36, r * .25);
    ctx.fillStyle = '#ffe2b4'; ctx.fill();
    ctx.restore();
  });
}

// A lens glint: long thin cross of light, for the moment a ray faces the light.
function glintSprite() {
  return sprite('ray-shower:glint', 160, 160, (ctx, w) => {
    const r = w / 2;
    ctx.translate(r, r);
    ctx.globalCompositeOperation = 'lighter';
    for (let i = 0; i < 4; i++) {
      ctx.save(); ctx.rotate(i * Math.PI / 2 + Math.PI / 4 * 0);
      const g = ctx.createLinearGradient(0, 0, r, 0);
      g.addColorStop(0, 'rgba(255,255,255,.95)'); g.addColorStop(.2, 'rgba(255,236,210,.5)'); g.addColorStop(.6, 'rgba(211,182,255,.16)'); g.addColorStop(1, 'rgba(184,199,255,0)');
      ctx.fillStyle = g;
      ctx.beginPath(); ctx.moveTo(0, -1.4); ctx.lineTo(r, 0); ctx.lineTo(0, 1.4); ctx.closePath(); ctx.fill();
      ctx.restore();
    }
    const g = ctx.createRadialGradient(0, 0, 0, 0, 0, r * .3);
    g.addColorStop(0, 'rgba(255,255,255,.9)'); g.addColorStop(.3, 'rgba(255,240,220,.35)'); g.addColorStop(1, 'rgba(255,220,190,0)');
    ctx.fillStyle = g; ctx.fillRect(-r * .3, -r * .3, r * .6, r * .6);
  });
}

// The warm light from above: brightest along the top, gold in the middle
// shading to pearl pink and lilac at the sides. Painted once, small.
function lightSprite(w: number, h: number) {
  const W = Math.max(16, Math.ceil(w / 4)), H = Math.max(8, Math.ceil(h / 4));
  return sprite(`ray-shower:light:${w}x${h}`, W, H, (ctx, cw, ch) => {
    const pink = rgb('#f4b6d4'), gold = rgb('#ffcf8e'), lilac = rgb('#d3b6ff'), cream = rgb('#fff1d6');
    for (let x = 0; x < cw; x++) {
      const u = (x + .5) / cw;
      // Colour across, and how far down the light reaches.
      const c = u < .62 ? mixC(pink, gold, smooth(.05, .55, u)) : mixC(gold, lilac, smooth(.7, 1, u));
      const spot = Math.exp(-Math.pow((u - .62) / .2, 2)), reach = .45 + .25 * spot, a = .1 + .12 * spot;
      const g = ctx.createLinearGradient(0, 0, 0, ch * reach);
      g.addColorStop(0, css(mixC(c, cream, spot * .5), a)); g.addColorStop(.3, css(c, a * .45)); g.addColorStop(.65, css(c, a * .12)); g.addColorStop(1, css(c, 0));
      ctx.fillStyle = g; ctx.fillRect(x, 0, 1, ch);
    }
  });
}
const mixC = (a: number[], b: number[], k: number): [number, number, number] => [a[0]! + (b[0]! - a[0]!) * k, a[1]! + (b[1]! - a[1]!) * k, a[2]! + (b[2]! - a[2]!) * k];

// --- The effect ------------------------------------------------------------------

const rayShower: Fx<State> = {
  setup(box, rand) {
    // Smaller in small boxes, but not so small the far ones vanish.
    const k = clamp(Math.sqrt(box.w * box.h) / 427, .6, 1.2);
    const rays: Ray[] = [];
    const add = (layer: 0 | 1 | 2, n: number) => {
      for (let i = 0; i < n; i++) {
        const size = (layer === 0 ? 7 + 4 * rand() : layer === 1 ? 15 + 7 * rand() : 34 + 14 * rand()) * k;
        rays.push({
          layer, slot: i, slots: n, size, speed: (layer === 0 ? 9 + 6 * rand() : layer === 1 ? 17 + 8 * rand() : 30 + 10 * rand()) * k,
          y0: rand() * 10000, seed: Math.floor(rand() * 1e6),
          spin: (rand() - .5) * (layer === 2 ? .5 : .9), turn: .5 + .7 * rand(), sway: (layer + 1) * (3 + 5 * rand()) * k,
          eight: rand() < (layer === 0 ? .25 : .4), pearl: PEARL[Math.floor(rand() * PEARL.length)]!, light: .75 + .25 * rand(),
        });
      }
    };
    const area = box.w * box.h / 10000 * box.dense;
    // Small boxes get relatively more: the rays there are smaller too.
    const small = clamp(18 / Math.max(1, area), 1, 2.2);
    add(0, clamp(Math.round(area * 1.5 * small), 10, 40));
    add(1, clamp(Math.round(area * .62 * small), 4, 16));
    add(2, clamp(Math.round(area * .14 * small), 1, 4));
    return { rays, w: box.w, h: box.h, k, margin: 60 * k };
  },
  draw(ctx, s, box, t) {
    const { w, h } = box;
    // The warm light from above, breathing slowly.
    ctx.globalCompositeOperation = 'lighter';
    const light = lightSprite(w, h);
    ctx.imageSmoothingEnabled = true;
    ctx.globalAlpha = .85 + .15 * noise1(t * .15);
    ctx.drawImage(light, 0, 0, light.width - GAP, light.height, 0, 0, w, h);

    for (const layer of [0, 1, 2] as const) for (const r of s.rays) if (r.layer === layer) drawRay(ctx, s, r, t);
    ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'source-over';
  },
};
export default rayShower;

// Where a ray is at time t: it falls, wrapping round to a new spot above the
// top each time it leaves the bottom, and sways as it goes.
const P = { x: 0, y: 0 };
function place(s: State, r: Ray, t: number) {
  const L = s.h + s.margin * 2, d = r.y0 + r.speed * t, cycle = Math.floor(d / L);
  P.y = d - cycle * L - s.margin;
  // Each ray keeps to its own strip across the box, so they never clump.
  const lane = (r.slot + .15 + .7 * hash(r.seed, cycle, 1)) / r.slots;
  P.x = (.03 + .94 * lane) * s.w + r.sway * (Math.sin(t * .5 + r.seed) * .6 + noise1(t * .23 + r.seed % 97) * .8);
  return P;
}

function drawRay(ctx: CanvasRenderingContext2D, s: State, r: Ray, t: number) {
  const p = place(s, r, t), x = p.x, y = p.y;
  // Dimmer and smaller far away; fades in and out at the edges so nothing pops.
  const depth = r.layer === 0 ? .55 : .85;
  const edge = smooth(-s.margin * .6, s.h * .12, y) * (1 - smooth(s.h * .9, s.h + s.margin * .6, y));
  // Spin in the plane, and tumble: the ray narrows and widens as it turns.
  const angle = r.spin * t + r.seed;
  const face = Math.cos(r.turn * t + r.seed * .37);
  const wide = .5 + .5 * Math.abs(face);
  const glint = Math.pow(Math.max(0, face), 18);
  const alpha = depth * r.light * edge;
  if (alpha < .01) return;

  // Glitter shed behind the nearer rays.
  if (r.layer > 0) glitter(ctx, s, r, t);

  if (r.layer === 2) {
    // Near: out of focus.
    stamp(ctx, bokehSprite(r.pearl), x, y, r.size * 2.2, alpha * (.75 + .25 * glint));
    return;
  }
  // Each ray lights the air around it a little.
  if (r.layer === 1) stamp(ctx, glow('#ffb46a', .04), x, y, r.size * 3.6, alpha * .3);
  const img = raySprite(r.eight), iw = img.width - GAP, ih = img.height, size = r.size * 2.6;
  ctx.save();
  ctx.translate(x, y); ctx.rotate(angle); ctx.scale(wide, 1);
  ctx.globalAlpha = Math.min(1, alpha * (.8 + .35 * glint));
  ctx.drawImage(img, 0, 0, iw, ih, -size / 2, -size / 2, size, size);
  ctx.restore();
  if (glint > .02) {
    stamp(ctx, glintSprite(), x, y, r.size * (r.layer === 0 ? 3.2 : 4.2), glint * edge * .9);
    stamp(ctx, glow('#ffe3b8', .1), x, y, r.size * 2.4, glint * edge * .35);
  }
}

// Glitter: specks left along the ray's path, hanging, twinkling and fading.
function glitter(ctx: CanvasRenderingContext2D, s: State, r: Ray, t: number) {
  const every = r.layer === 2 ? .09 : .13, n = r.layer === 2 ? 14 : 11, last = Math.floor(t / every);
  for (let i = 0; i < n; i++) {
    const j = last - i, born = j * every, age = t - born, life = every * n;
    if (hash(r.seed, j, 2) < .35) continue;
    const p = place(s, r, born);
    const dx = (hash(r.seed, j, 3) - .5) * r.size * .9, dy = (hash(r.seed, j, 4) - .5) * r.size * .5;
    const x = p.x + dx + (hash(r.seed, j, 5) - .5) * 6 * age, y = p.y + dy + 4 * age * s.k;
    const fade = (1 - age / life) * smooth(0, .08, age);
    const twinkle = .45 + .55 * Math.max(0, Math.sin(age * (9 + 7 * hash(r.seed, j, 6)) + j));
    const c = hash(r.seed, j, 7);
    stamp(ctx, point(c < .5 ? '#ffe2b0' : PEARL[Math.floor(c * 10) % PEARL.length]!), x, y, (r.layer === 2 ? 8 : 6) * s.k + 2.5, fade * twinkle);
  }
}
