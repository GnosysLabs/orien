// Diamond dust: ice crystals hanging in still, freezing air, as on the
// coldest sunny mornings. Tiny crystals drift slowly down, turning as they go,
// and each one now and then catches the low sun and flashes: a sharp white
// point, a six- or four-point star, and a thin rainbow fringe where the ice
// splits the light. A few close crystals tumble by as tiny hexagonal plates,
// the nearest as soft out-of-focus hexagons, all in a faint cold haze.
import { sprite, type Fx } from './engine.ts';
import { count, lerp, noise3, smooth, TAU } from './kit.ts';
import { bloom, dab, dabOval, falloff, radial, scaleFor } from './_sparks.ts';

type Crystal = {
  x: number; y: number; depth: number; size: number; seed: number;
  spin: number; turn: number;   // its tumble, which brings it face-on to the sun
  tilt: number; roll: number;   // a slower second turn, so flashes come irregularly
  angle: number; star: number;  // how its flare is turned, and which flare (4 or 6 points)
  tint: number;                 // the colour of its flash
  fall: number;
};
type State = { crystals: Crystal[]; k: number; seed: number };

// A crystal at rest: a tiny cold-white point.
const point = () => radial('ice-point', 24, r => [lerp(245, 170, r), lerp(250, 210, r), 255, Math.max(1 - smooth(.12, .3, r), falloff(r, .3) * .4)]);
const coldHaze = () => radial('ice-haze', 96, r => [lerp(210, 150, r), lerp(230, 190, r), 255, bloom(r)]);

// The flash: a white-hot point, a cold bloom, star rays split into colour at
// their tips, and a faint rainbow ring.
// Most flashes are white; some carry the faint colour of a diamond's fire.
const TINTS = ['220,235,255', '190,215,255', '255,205,235', '255,230,190', '200,255,235'];
function flareSprite(points: 4 | 6, tint: number) {
  return sprite('ice-flare:' + points + ':' + tint, 160, 160, (ctx, w) => {
    const ink = TINTS[tint]!;
    const r = w / 2;
    ctx.translate(r, r);
    ctx.globalCompositeOperation = 'lighter';
    // Bloom.
    const g = ctx.createRadialGradient(0, 0, 0, 0, 0, r * .5);
    for (let i = 0; i <= 10; i++) { const k = i / 10; g.addColorStop(k, `rgba(${ink},${(bloom(k) * .6).toFixed(3)})`); }
    ctx.fillStyle = g; ctx.fillRect(-r, -r, w, w);
    // Rainbow ring: violet inside to red outside.
    const ring = ctx.createRadialGradient(0, 0, r * .2, 0, 0, r * .36);
    const hues: [number, string][] = [[0, 'rgba(150,90,255,0)'], [.18, 'rgba(130,110,255,.2)'], [.38, 'rgba(80,210,255,.24)'], [.54, 'rgba(110,255,150,.22)'],
      [.7, 'rgba(255,236,100,.2)'], [.85, 'rgba(255,130,80,.16)'], [1, 'rgba(255,80,90,0)']];
    for (const [k, c] of hues) ring.addColorStop(k, c);
    ctx.fillStyle = ring; ctx.fillRect(-r, -r, w, w);
    // Rays, drawn in red, green and blue a little apart: white along the
    // middle, with the colours fanning out towards the tips.
    const inks: [string, number, number][] = [['255,80,70', 1, 1.3], ['90,255,120', .86, 1], ['90,140,255', .72, .8]];
    for (let i = 0; i < points; i++) {
      const a = i / points * TAU, long = points === 4 ? (i % 2 ? .72 : 1) : (i % 3 === 0 ? 1 : .8);
      ctx.save(); ctx.rotate(a);
      for (const [rgb, reach, wide] of inks) {
        const len = r * .98 * long * reach, half = w * .011 * wide;
        const ray = ctx.createLinearGradient(0, 0, len, 0);
        ray.addColorStop(0, `rgba(${rgb},1)`); ray.addColorStop(.3, `rgba(${rgb},.55)`); ray.addColorStop(1, `rgba(${rgb},0)`);
        ctx.fillStyle = ray;
        ctx.beginPath(); ctx.moveTo(0, -half); ctx.lineTo(len, 0); ctx.lineTo(0, half); ctx.closePath(); ctx.fill();
      }
      ctx.restore();
    }
    // The white-hot centre.
    const core = ctx.createRadialGradient(0, 0, 0, 0, 0, r * .12);
    core.addColorStop(0, 'rgba(255,255,255,1)'); core.addColorStop(.35, `rgba(${ink},.8)`); core.addColorStop(1, `rgba(${ink},0)`);
    ctx.fillStyle = core; ctx.fillRect(-r, -r, w, w);
  });
}

// A close crystal: a tiny hexagonal plate of clear ice, light catching one edge.
const plate = () => sprite('ice-plate', 40, 40, (ctx, w) => {
  const r = w / 2;
  ctx.translate(r, r);
  ctx.beginPath();
  for (let i = 0; i < 6; i++) { const a = i / 6 * TAU; ctx.lineTo(Math.cos(a) * r * .8, Math.sin(a) * r * .8); }
  ctx.closePath();
  const g = ctx.createLinearGradient(-r, -r, r, r);
  g.addColorStop(0, 'rgba(230,242,255,.5)'); g.addColorStop(.55, 'rgba(160,200,255,.08)'); g.addColorStop(1, 'rgba(190,215,255,.16)');
  ctx.fillStyle = g; ctx.fill();
  const edge = ctx.createLinearGradient(-r, -r, r * .4, r * .4);
  edge.addColorStop(0, 'rgba(255,255,255,.95)'); edge.addColorStop(1, 'rgba(200,225,255,0)');
  ctx.lineWidth = w * .045; ctx.strokeStyle = edge; ctx.stroke();
});
// The nearest: out of focus, a soft hexagon of light as a lens draws it,
// a touch brighter at the rim, with a cool inner and warm outer fringe.
function hexPath(ctx: CanvasRenderingContext2D, r: number) {
  ctx.beginPath();
  for (let i = 0; i < 6; i++) { const a = i / 6 * TAU + Math.PI / 6; ctx.lineTo(Math.cos(a) * r, Math.sin(a) * r); }
  ctx.closePath();
}
const hexBokeh = () => sprite('ice-hex-bokeh', 80, 80, (ctx, w) => {
  const r = w / 2;
  ctx.translate(r, r);
  ctx.globalCompositeOperation = 'lighter';
  hexPath(ctx, r * .9); ctx.fillStyle = 'rgba(255,170,190,.1)'; ctx.fill();
  hexPath(ctx, r * .86); ctx.fillStyle = 'rgba(255,230,200,.14)'; ctx.fill();
  hexPath(ctx, r * .82); ctx.fillStyle = 'rgba(130,195,255,.42)'; ctx.fill();
  ctx.globalCompositeOperation = 'destination-out';
  hexPath(ctx, r * .74); ctx.fillStyle = 'rgba(0,0,0,.4)'; ctx.fill();
});

const diamondDust: Fx<State> = {
  warm: 8,
  setup(box, rand) {
    const n = count(box, 15, 80, 320);
    const crystals: Crystal[] = [];
    for (let i = 0; i < n; i++) {
      const roll = rand(), depth = roll < .012 ? .95 + rand() * .05 : roll < .045 ? .8 + rand() * .15 : roll < .6 ? rand() * .35 : .35 + rand() * .45;
      crystals.push({
        x: rand() * box.w, y: rand() * box.h, depth, size: .7 + rand() * .6, seed: rand() * 100,
        spin: rand() * TAU, turn: (.8 + rand() * 1.8) * (rand() < .5 ? -1 : 1),
        tilt: rand() * TAU, roll: (.2 + rand() * .5) * (rand() < .5 ? -1 : 1),
        angle: (rand() - .5) * .35, star: rand() < .6 ? 6 : 4, fall: .6 + rand() * .8,
        tint: rand() < .5 ? 0 : 1 + Math.floor(rand() * 4),
      });
    }
    crystals.sort((a, b) => a.depth - b.depth);
    return { crystals, k: scaleFor(box), seed: rand() * 100 };
  },
  update(s, box, t, dt) {
    const { w, h } = box, k = s.k;
    for (const c of s.crystals) {
      const pace = .3 + c.depth * 1.1;
      // Still air: a very slow fall and the faintest sway.
      c.x += (noise3(c.x * .006, c.y * .006, t * .04 + c.seed) * 5 + 1.5) * k * pace * dt;
      c.y += (4 * c.fall + noise3(c.y * .006, t * .05, c.seed) * 2) * k * pace * dt;
      c.spin += c.turn * dt; c.tilt += c.roll * dt;
      const pad = c.depth > .8 ? 70 : 60;
      if (c.y > h + pad) { c.y -= h + pad * 2; c.x = (c.x + w * .618) % w; }
      if (c.x > w + pad) c.x -= w + pad * 2; else if (c.x < -pad) c.x += w + pad * 2;
    }
  },
  draw(ctx, s, box, t) {
    const { w, h, dpr } = box, k = s.k;
    ctx.globalCompositeOperation = 'lighter';

    // Cold air, lit faintly from the upper right where the low sun is.
    dabOval(ctx, dpr, coldHaze(), w * .95, -h * .2, w * 1.1, h * 1.6, 0, .14);

    for (const c of s.crystals) {
      const d = c.depth;
      // The sunlight shifts slowly through the air, so the sparkle comes and
      // goes in broad patches rather than evenly everywhere.
      const sun = .15 + 1.25 * smooth(-.3, .5, noise3(c.x * .0035 - t * .05, c.y * .006, t * .02 + s.seed));
      // Face-on to the sun: a sharp, brief peak in its tumble.
      const face = Math.min(1, Math.max(0, Math.cos(c.spin)) ** 28 * (.25 + .75 * Math.max(0, Math.cos(c.tilt)) ** 2) * sun);
      if (d >= .95) {
        const size = (16 + 300 * (d - .95)) * k * c.size;
        const near = Math.max(0, Math.cos(c.spin)) ** 6 * (.4 + .6 * Math.max(0, Math.cos(c.tilt)));
        dabOval(ctx, dpr, hexBokeh(), c.x, c.y, size, size, .1, .65 * near * near);
        continue;
      }
      if (d >= .8) {
        // A tiny plate of ice tumbling past.
        const open = Math.abs(Math.cos(c.spin)), size = (5 + 4 * c.size) * k;
        dabOval(ctx, dpr, plate(), c.x, c.y, size * Math.max(.2, open), size, c.tilt * .5, .05 + .95 * open ** 4);
      } else {
        const near = d / .8, size = lerp(3, 6, near) * k * c.size;
        const twinkle = (.5 + .5 * Math.cos(c.spin * 3 + c.tilt * 2)) ** 2;
        dab(ctx, point(), c.x, c.y, size, lerp(.35, 1, near) * (.3 + .7 * twinkle) * (.5 + .4 * sun) + face);
      }
      if (face > .02) {
        const star = lerp(32, 92, Math.min(1, d / .8)) * k * (.45 + .55 * face) * c.size;
        dabOval(ctx, dpr, flareSprite(c.star === 6 ? 6 : 4, c.tint), c.x, c.y, star, star, c.angle, face ** .7 * lerp(.7, 1, d));
      }
    }
  },
};
export default diamondDust;
