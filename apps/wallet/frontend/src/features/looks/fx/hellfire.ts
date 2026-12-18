// Hellfire: a wall of flame roaring up from the bottom of the box. Tongues of
// fire lick upwards, white-hot at the root, orange in the body and deep red at
// the tips, the very last of them going crimson before they tear away into dark
// smoke. Low on the left where the avatar sits, rising higher to the right.
// Sparks spin up out of it on the hot air, the air above it shimmers, and the
// glow lights the box.
//
// The fire is worked out on a coarse grid (a few CSS pixels a cell) and
// stretched over the box, which makes it soft; a much smaller copy laid over
// the top makes it glow.
import { GAP, sprite, type Fx } from './engine.ts';
import { clamp, count, glow, lerp, smooth } from './kit.ts';
import { field, pack, ramp, show, tn, type Field } from './_elements.ts';

type Ember = { x: number; y: number; vx: number; vy: number; age: number; life: number; size: number; seed: number };
type State = {
  fire: Field; smoke: Field; bloom: HTMLCanvasElement;
  cs: number; top: number; unit: number;
  reach: Float32Array; // how tall the fire stands at each column, in design pixels
  tongues: Float32Array; // how high its tongues are licking there right now, 0..1
  embers: Ember[]; rand: () => number; seed: number;
};

// Fire colour by heat, 0 (gone) to 1 (white hot): [heat, r, g, b, alpha].
const FIRE = ramp([
  [0, 70, 0, 40, 0],
  [.08, 105, 0, 50, .25],
  [.18, 165, 8, 36, .62],
  [.3, 218, 34, 12, .9],
  [.44, 248, 80, 10, .98],
  [.6, 255, 118, 18, 1],
  [.75, 255, 152, 34, 1],
  [.87, 255, 194, 76, 1],
  [.95, 255, 230, 150, 1],
  [1, 255, 248, 220, 1],
]);
// Smoke by thickness: lit a dull red low down, near black higher up.
const SMOKE_LOW = [70, 20, 14], SMOKE_HIGH = [18, 12, 14];

/** A spark drawn out into a short streak, pointing right: white-hot when
 *  fresh, or cooled to orange-red. */
function streak(cool: boolean) {
  return sprite('hellfire:streak:' + (cool ? 'cool' : 'hot'), 64, 16, (ctx, w, h) => {
    const g = ctx.createRadialGradient(w * .75, h / 2, 0, w * .75, h / 2, w * .75);
    g.addColorStop(0, cool ? 'rgba(255,170,80,1)' : 'rgba(255,252,235,1)');
    g.addColorStop(.07, cool ? 'rgba(255,110,40,.9)' : 'rgba(255,226,160,.95)');
    g.addColorStop(.2, cool ? 'rgba(230,50,20,.45)' : 'rgba(255,150,50,.5)');
    g.addColorStop(.5, cool ? 'rgba(180,20,20,.1)' : 'rgba(255,80,20,.12)');
    g.addColorStop(1, 'rgba(160,20,10,0)');
    ctx.translate(w * .75, h / 2); ctx.scale(1, h / w * 1.8); ctx.translate(-w * .75, -h / 2);
    ctx.fillStyle = g; ctx.fillRect(0, -h * 4, w, h * 9);
  });
}
/** The orange light around a spark. */
function halo() {
  return sprite('hellfire:halo', 48, 48, (ctx, w) => {
    const r = w / 2, g = ctx.createRadialGradient(r, r, 0, r, r, r);
    g.addColorStop(0, 'rgba(255,190,90,.9)'); g.addColorStop(.12, 'rgba(255,140,50,.5)'); g.addColorStop(.3, 'rgba(255,90,30,.18)');
    g.addColorStop(.6, 'rgba(255,60,20,.05)'); g.addColorStop(1, 'rgba(255,40,10,0)');
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
  });
}

function spawn(e: Ember, s: State, box: { w: number; h: number }, fresh: boolean) {
  const r = s.rand, u = s.unit;
  // More sparks where the fire stands tall.
  let x = 0;
  for (let k = 0; k < 3; k++) { x = r() * box.w; if (r() < .2 + .8 * x / box.w) break; }
  const col = s.reach[Math.min(s.reach.length - 1, Math.floor(x / s.cs))] ?? 60;
  e.x = x;
  e.y = box.h - col * u * (.3 + r() * .7);
  e.vx = (r() - .5) * 30 * u;
  e.vy = -(30 + r() * 60) * u;
  e.life = 1.2 + r() * 2.4;
  e.age = fresh ? r() * e.life : 0;
  // Mostly fine sparks, now and then a fat one.
  e.size = (1 + r() * r() * r() * 2.2) * Math.max(.75, u);
  e.seed = r() * 100;
}

const hellfire: Fx<State> = {
  warm: 3,
  setup(box, rand) {
    const { w, h } = box;
    // Everything is designed on a 240 px tall header and scaled from there.
    const unit = Math.max(h, 90) / 240;
    // Cell size: about 260 cells across a big header, coarser in small spots.
    const cs = Math.max(2.4, w / 260) / Math.sqrt(Math.max(.45, box.dense));
    const cols = Math.ceil(w / cs) + 1, rows = Math.ceil(h * .74 / cs) + 1;
    const fire = field(cols, rows);
    // Smoke is softer still: half as many cells each way.
    const smoke = field(Math.ceil(cols / 2) + 1, Math.ceil(rows / 2) + 1);
    const bloom = document.createElement('canvas');
    bloom.width = Math.ceil(cols / 5); bloom.height = Math.ceil(rows / 5);
    // How tall the fire stands along the box: low under the avatar and name,
    // climbing to the right, with a little seeded unevenness.
    const reach = new Float32Array(cols);
    const lump = rand() * 30;
    for (let i = 0; i < cols; i++) {
      const k = i * cs / w;
      const rise = lerp(.13, .4, smooth(.15, 1, k));
      reach[i] = (rise + .05 * (tn(i * cs / unit * .012 + lump, 3.3) - .5)) * 240;
    }
    const s: State = { fire, smoke, bloom, cs, top: h - rows * cs, unit, reach, tongues: new Float32Array(cols), embers: [], rand, seed: rand() * 20 };
    const n = count(box, 2.4, 8, 56);
    for (let i = 0; i < n; i++) { const e = {} as Ember; spawn(e, s, box, true); s.embers.push(e); }
    return s;
  },

  update(s, box, t, dt) {
    const u = s.unit;
    for (const e of s.embers) {
      e.age += dt;
      if (e.age >= e.life || e.y < -12 || e.x < -12 || e.x > box.w + 12) { spawn(e, s, box, false); continue; }
      // Hot air: rising faster as it goes, pushed about by eddies.
      const ax = (tn(e.x / u * .018 + e.seed, e.y / u * .018 - t * .9) - .5) * 900;
      e.vx += ax * u * dt;
      e.vy -= 28 * u * dt;
      e.vx *= 1 - 1.4 * dt; e.vy *= 1 - .35 * dt;
      e.x += e.vx * dt; e.y += e.vy * dt;
    }
  },

  draw(ctx, s, box, t) {
    const { w, h, dpr } = box, { fire, smoke, cs, unit, reach } = s;
    const seed = s.seed, ceiling = (h - s.top) / unit;

    // A deep red light low in the box, as if the ground itself were burning.
    ctx.globalCompositeOperation = 'lighter';
    const under = ctx.createLinearGradient(0, h, 0, h * .3);
    under.addColorStop(0, 'rgba(160,26,6,.45)'); under.addColorStop(.4, 'rgba(100,12,10,.16)'); under.addColorStop(1, 'rgba(60,0,20,0)');
    ctx.fillStyle = under; ctx.fillRect(0, h * .3, w, h * .7);
    ctx.globalCompositeOperation = 'source-over';

    // Smoke torn off the tips, rolling up and thinning out.
    {
      const px = smoke.px, fw = smoke.w, fh = smoke.h, scs = cs * 2;
      for (let j = 0; j < fh; j++) {
        const Y = (h - (s.top + (j + .5) * scs)) / unit;
        for (let i = 0; i < fw; i++) {
          const X = (i + .5) * scs / unit;
          const base = reach[Math.min(reach.length - 1, i * 2)]!;
          const v = Y / base;
          // Thickest just above the flames, gone well above them.
          const band = smooth(.5, 1.2, v) * (1 - smooth(1.4, 2.6, v)) * (1 - smooth(ceiling * .7, ceiling, Y));
          if (band <= 0) { px[j * fw + i] = 0; continue; }
          const curl = (tn(X * .012 + 9, (Y - t * 22) * .012) - .5) * 60;
          const d = tn((X + curl) * .022 - seed, (Y - t * 34) * .02) * .7 + tn(X * .05 + 3, (Y - t * 50) * .045) * .3;
          const a = clamp((d - .42) * 3.2) * band;
          if (a <= .01) { px[j * fw + i] = 0; continue; }
          const lit = 1 - smooth(.6, 1.8, v);
          px[j * fw + i] = pack(lerp(SMOKE_HIGH[0]!, SMOKE_LOW[0]!, lit), lerp(SMOKE_HIGH[1]!, SMOKE_LOW[1]!, lit),
            lerp(SMOKE_HIGH[2]!, SMOKE_LOW[2]!, lit), a * .62);
        }
      }
      show(smoke);
      ctx.imageSmoothingEnabled = true; ctx.imageSmoothingQuality = 'high';
      ctx.drawImage(smoke.canvas, 0, s.top, smoke.w * scs, smoke.h * scs);
    }

    // The fire, cell by cell: a bright front sheet of flame, and a taller,
    // cooler one behind it for depth.
    const px = fire.px, fw = fire.w, fh = fire.h, tongues = s.tongues;
    // Tongues: the fire's height rises and falls along the box, and keeps
    // changing as they lick up and drop back.
    for (let i = 0; i < fw; i++) {
      const X = (i + .5) * cs / unit;
      tongues[i] = tn(X * .022 + seed, t * .7 + seed) * .6 + tn(X * .05 - seed, t * 1.4) * .4;
    }
    for (let j = 0; j < fh; j++) {
      // Height above the bottom of the box, in design pixels.
      const Y = (h - (s.top + (j + .5) * cs)) / unit;
      // Heat shimmer: each row of air wobbles sideways a little, quickly.
      const shimmer = Math.sin(Y * .21 - t * 9.3) * .9 + Math.sin(Y * .43 - t * 13.1 + 2) * .6;
      for (let i = 0; i < fw; i++) {
        const X = (i + .5) * cs / unit;
        const tongue = tongues[i]!, top = reach[i]! * (.6 + .9 * tongue);
        const v = Y / top;
        if (v > 2.2) { px[j * fw + i] = 0; continue; }
        // The flame sways and curls, more the higher it climbs.
        const lean = Math.min(1.3, v);
        const wx = X + (tn(X * .016 + 40, (Y - t * 60) * .02) - .5) * 52 * lean + shimmer * lean;
        // Turbulence streaming upwards, stretched tall like flame: big slow
        // billows and fast fine flicker.
        const billow = tn(wx * .05, (Y - t * 120) * .017 + seed);
        const flick = tn(wx * .085 + 13, (Y - t * 210) * .036);
        const n = (billow * .68 + flick * .32 - .5) * 2;
        // Inside the flame where the turbulence lets it reach; hottest low down.
        let heat = (1 + 1.25 * n - v) * (.68 + .26 * tongue);
        // The back sheet: taller, slower, cooler.
        const back = (1.3 + 2.2 * (tn(wx * .036 + 77, (Y - t * 80) * .013 - seed) - .5) - v) * .48;
        if (back > heat) heat = back;
        // Never up to the top of the grid.
        heat -= smooth(ceiling * .72, ceiling, Y);
        px[j * fw + i] = heat <= 0 ? 0 : FIRE[heat >= 1 ? 255 : (heat * 255) | 0]!;
      }
    }
    show(fire);
    const fireW = fw * cs, fireH = fh * cs;
    ctx.drawImage(fire.canvas, 0, s.top, fireW, fireH);

    // Glow: the fire again, much smaller, spread wide and added on top, and
    // drifting up a little, as the light fills the hot air above.
    const bl = s.bloom.getContext('2d');
    ctx.globalCompositeOperation = 'lighter';
    if (bl) {
      bl.globalCompositeOperation = 'copy';
      bl.imageSmoothingEnabled = true; bl.imageSmoothingQuality = 'high';
      bl.drawImage(fire.canvas, 0, 0, s.bloom.width, s.bloom.height);
      ctx.globalAlpha = .7;
      ctx.drawImage(s.bloom, -fireW * .02, s.top - fireH * .14, fireW * 1.04, fireH * 1.16);
    }
    ctx.globalAlpha = .3;
    ctx.drawImage(fire.canvas, 0, s.top, fireW, fireH);

    // The fire's light on the air above it, strongest where it stands tallest.
    const air = glow('#ff4a12', .04);
    ctx.globalAlpha = .3;
    ctx.drawImage(air, 0, 0, air.width - GAP, air.height, w * .2, h * .3, w * 1.2, h * 1.3);

    // Sparks riding the heat, white-hot when fresh, cooling to red.
    const hot = streak(false), cool = streak(true), sw = hot.width - GAP, sh = hot.height, ha = halo(), hw = ha.width - GAP;
    for (const e of s.embers) {
      const k = e.age / e.life;
      const a = clamp(e.age / .15) * (1 - smooth(.4, 1, k)) * (.55 + .45 * tn(e.seed, t * 7));
      if (a < .02) continue;
      const speed = Math.hypot(e.vx, e.vy) || 1;
      const len = (6 + clamp(speed * .06, 0, 16)) * e.size, wid = 4.4 * e.size;
      const c = e.vx / speed, sn = e.vy / speed;
      ctx.setTransform(dpr * c, dpr * sn, -dpr * sn, dpr * c, dpr * e.x, dpr * e.y);
      ctx.globalAlpha = a * (1 - k * .4);
      ctx.drawImage(ha, 0, 0, hw, hw, -9 * e.size, -9 * e.size, 18 * e.size, 18 * e.size);
      const warmth = smooth(.15, .75, k);
      ctx.globalAlpha = a * (1 - warmth);
      ctx.drawImage(hot, 0, 0, sw, sh, -len * .75, -wid / 2, len, wid);
      ctx.globalAlpha = a * warmth;
      ctx.drawImage(cool, 0, 0, sw, sh, -len * .75, -wid / 2, len, wid);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
  },
};
export default hellfire;
