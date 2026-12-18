// Bubbles: soap bubbles rising slowly through the air. Each is almost
// clear, with a thin film of rainbow colour swirling over it, strongest at
// the rim, a bright reflection of a window on its upper side and a softer
// glow of light low on the other. They wobble gently as they rise and drift,
// at many sizes and depths. Now and then one pops: its film vanishes in a
// blink and a fine spray of droplets falls away.
import { GAP, sprite, type Box, type Fx } from './engine.ts';
import { clamp, count, hump, lerp, noise2, noise3, smooth, TAU } from './kit.ts';
import { soften, softenCanvas } from './_drift.ts';

type Bubble = {
  x: number; y: number;
  /** Diameter, CSS px. */
  size: number;
  /** 0 far .. 1 near. */
  z: number;
  rise: number; seed: number;
  /** Which film it wears, and how its colours swirl. */
  film: number; swirl: number; swirlRate: number;
  /** Wobble: how hard, how fast, along which axis. */
  wob: number; wobRate: number; axis: number;
  /** Height at which it pops, if it does. */
  popAt: number;
};
type Drop = { x: number; y: number; vx: number; vy: number; life: number; span: number; size: number };
type Pop = { x: number; y: number; size: number; age: number; film: number; swirl: number };
type State = { bubbles: Bubble[]; drops: Drop[]; pops: Pop[]; rand: () => number; scale: number; seed: number };

/** The colour soap film shows at a given thickness: the bands run gold,
 *  magenta, blue, teal and round again, softened towards white. */
function interference(t: number): [number, number, number] {
  const k = TAU * t;
  const r = .5 + .5 * Math.cos(k), g = .5 + .5 * Math.cos(k - 2.2), b = .5 + .5 * Math.cos(k - 4.2);
  return [lerp(r, 1, .28) * 255, lerp(g, 1, .28) * 255, lerp(b, 1, .28) * 255];
}

/** The radius of the bubble in a sprite `w` across, leaving room for blur. */
const radius = (w: number, soft: number) => w / 2 - (soft ? soft * 3 + 1 : 1);

/** A bubble's film, painted pixel by pixel: swirling bands of colour,
 *  faint across the middle and strong towards the rim. `soft` blurs it for
 *  close, out-of-focus bubbles. */
function film(variant: number, res: number, soft: number) {
  return sprite(`bubble-film:${variant}:${res}:${soft}`, res, res, (ctx, w) => {
    const image = ctx.createImageData(w, w), d = image.data, c = w / 2, R = radius(w, soft), seed = variant * 17.3 + 3;
    for (let y = 0; y < w; y++) {
      for (let x = 0; x < w; x++) {
        const nx = (x + .5 - c) / R, ny = (y + .5 - c) / R, r = Math.hypot(nx, ny);
        if (r > 1) continue;
        // Swirl: turn the noise more towards the rim, as the film flows round.
        const a = Math.atan2(ny, nx) + r * r * 1.8, sx = Math.cos(a) * r, sy = Math.sin(a) * r;
        const thick = .5 * noise3(sx * 1.6 + seed, sy * 1.6, seed) + .25 * noise3(sx * 3.4, sy * 3.4 + seed, seed + 5) + ny * .35 + r * .4;
        const [cr, cg, cb] = interference(thick * 1.3 + variant * .21);
        // Fresnel: the film shows most where we see it at a glancing angle, at the rim.
        const rim = smooth(.55, .97, r);
        const white = smooth(.9, .985, r) * .45;
        const alpha = (.07 + .62 * rim * rim) * (1 - smooth(.975, 1, r));
        const i = (y * w + x) * 4;
        d[i] = lerp(cr, 255, white); d[i + 1] = lerp(cg, 255, white); d[i + 2] = lerp(cb, 255, white); d[i + 3] = alpha * 255;
      }
    }
    soften(image, soft);
    ctx.putImageData(image, 0, 0);
  });
}

/** The light on a bubble, which doesn't turn with the film: a bright window
 *  reflected up and to the left, a soft glow low on the right, a faint dark
 *  edge so it reads over a bright picture too. */
function shine(res: number, soft: number) {
  return sprite(`bubble-shine:${res}:${soft}`, res, res, (ctx, w) => {
    const c = w / 2, R = radius(w, soft);
    ctx.translate(c, c);
    // Faint dark edge.
    ctx.strokeStyle = 'rgba(10,14,30,.22)'; ctx.lineWidth = Math.max(1, w * .014);
    ctx.beginPath(); ctx.arc(0, 0, R * .985, 0, TAU); ctx.stroke();
    // Soft secondary light: a crescent hugging the lower right rim.
    ctx.save();
    ctx.beginPath(); ctx.arc(0, 0, R * .95, 0, TAU); ctx.clip();
    const g = ctx.createRadialGradient(R * .42, R * .5, 0, R * .42, R * .5, R * .62);
    g.addColorStop(0, 'rgba(255,255,255,.34)'); g.addColorStop(.5, 'rgba(240,250,255,.12)'); g.addColorStop(1, 'rgba(240,250,255,0)');
    ctx.fillStyle = g;
    ctx.beginPath(); ctx.arc(0, 0, R * .95, 0, TAU); ctx.arc(-R * .1, -R * .12, R * .9, 0, TAU, true); ctx.fill();
    ctx.restore();
    // The window: a curved, four-paned reflection on the upper left.
    ctx.save();
    ctx.rotate(-Math.PI / 4);
    ctx.translate(0, -R * .6);
    const ww = R * .5, wh = R * .24;
    const glass = ctx.createLinearGradient(0, -wh / 2, 0, wh / 2);
    glass.addColorStop(0, 'rgba(255,255,255,.95)'); glass.addColorStop(1, 'rgba(255,255,255,.55)');
    ctx.fillStyle = glass;
    ctx.beginPath();
    // Curved to follow the sphere: the top edge arcs more than the bottom.
    ctx.moveTo(-ww / 2, -wh / 2 + wh * .2);
    ctx.quadraticCurveTo(0, -wh / 2 - wh * .25, ww / 2, -wh / 2 + wh * .2);
    ctx.lineTo(ww / 2 * .86, wh / 2);
    ctx.quadraticCurveTo(0, wh / 2 - wh * .2, -ww / 2 * .86, wh / 2);
    ctx.closePath(); ctx.fill();
    // The window's frame, as thin dark bars.
    ctx.globalCompositeOperation = 'destination-out';
    ctx.fillStyle = 'rgba(0,0,0,.8)';
    ctx.fillRect(-w * .006, -wh * .7, w * .012, wh * 1.4);
    ctx.fillRect(-ww * .6, wh * .02 - w * .005, ww * 1.2, w * .01);
    ctx.restore();
    // A small bright point beside it.
    const p = ctx.createRadialGradient(-R * .2, -R * .66, 0, -R * .2, -R * .66, R * .09);
    p.addColorStop(0, 'rgba(255,255,255,.9)'); p.addColorStop(1, 'rgba(255,255,255,0)');
    ctx.fillStyle = p; ctx.fillRect(-R, -R, R * 2, R * 2);
    softenCanvas(ctx, w, w, soft);
  });
}

/** A droplet of the spray: a tiny bright bead. */
function bead() {
  return sprite('bubble-bead', 16, 16, (ctx, w) => {
    const r = w / 2, g = ctx.createRadialGradient(r, r, 0, r, r, r);
    g.addColorStop(0, 'rgba(255,255,255,1)'); g.addColorStop(.3, 'rgba(230,245,255,.7)'); g.addColorStop(1, 'rgba(200,230,255,0)');
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, w);
  });
}

function make(box: Box, rand: () => number, scale: number, z: number): Bubble {
  const size = (z > .9 ? 74 + rand() * 20 : 10 + z * z * 50 + rand() * rand() * 14) * scale;
  return {
    x: rand() * box.w, y: 0, size, z,
    rise: (10 + z * 22) * (.8 + rand() * .4) * scale, seed: rand() * 100,
    film: Math.floor(rand() * 3), swirl: rand() * TAU, swirlRate: (rand() < .5 ? -1 : 1) * (.15 + rand() * .25),
    wob: .025 + rand() * .03, wobRate: 2.2 + rand() * 1.6, axis: rand() * TAU,
    // About a third pop somewhere along the way; the rest float off the top.
    popAt: z < .9 && z > .3 && rand() < .38 ? (.12 + rand() * .7) * box.h : -1e9,
  };
}
/** Which size of sprite a bubble uses: three sizes cover them all, as film is slow to paint. */
const tier = (size: number, dpr: number) => { const need = size * dpr * 1.1; return need <= 44 ? 48 : need <= 92 ? 96 : 128; };
/** How long a pop's flash lasts, seconds. */
const POP = .22;
const depthOf = (rand: () => number) => rand() < .3 ? .1 + rand() * .25 : .4 + rand() * .45;

const bubbles: Fx<State> = {
  warm: 8,
  setup(box, rand) {
    const scale = clamp(.45 + .55 * box.h / 240, .62, 1.1);
    // Smaller boxes draw everything smaller, so they need more of it for the same look.
    const fill = 1 / (scale * scale);
    const n = count(box, .85 * fill, 7, 24), near = count(box, .06, 0, 1);
    const list: Bubble[] = [];
    for (let i = 0; i < n + near; i++) {
      const b = make(box, rand, scale, i < near ? .92 + rand() * .08 : depthOf(rand));
      b.y = rand() * (box.h + b.size * 2) - b.size;
      // Already above where it would pop: it won't.
      if (b.y < b.popAt) b.popAt = -1e9;
      list.push(b);
    }
    list.sort((a, b) => a.z - b.z);
    return { bubbles: list, drops: [], pops: [], rand, scale, seed: rand() * 50 };
  },
  update(s, box, t, dt) {
    const { w, h } = box;
    for (let i = 0; i < s.bubbles.length; i++) {
      const b = s.bubbles[i]!, depth = .5 + b.z * .7;
      // Rising, wandering on the air, with a slow drift to the right.
      b.y -= b.rise * (.85 + .3 * noise2(b.seed, t * .2)) * dt;
      b.x += (6 * depth * s.scale + 16 * s.scale * depth * noise2(b.seed + 40, t * .12)) * dt;
      b.swirl += b.swirlRate * dt;
      if (b.x > w + b.size) b.x -= w + b.size * 2;
      else if (b.x < -b.size) b.x += w + b.size * 2;
      const popped = b.y < b.popAt;
      if (popped) {
        // Pop: the film is gone in a blink, leaving a fine spray of droplets.
        s.pops.push({ x: b.x, y: b.y, size: b.size, age: 0, film: b.film, swirl: b.swirl });
        const many = Math.round(clamp(b.size / 3, 6, 16));
        for (let k = 0; k < many; k++) {
          const a = s.rand() * TAU, at = b.size * .45, speed = (30 + s.rand() * 50) * (.6 + b.size / 60) * s.scale;
          s.drops.push({
            x: b.x + Math.cos(a) * at, y: b.y + Math.sin(a) * at, vx: Math.cos(a) * speed, vy: Math.sin(a) * speed - 10 * s.scale,
            life: 0, span: .45 + s.rand() * .4, size: (1.4 + s.rand() * 1.6) * s.scale,
          });
        }
      }
      if (popped || b.y + b.size < -4) {
        // A new bubble rises in from below.
        const fresh = make(box, s.rand, s.scale, b.z > .9 ? .92 + s.rand() * .08 : depthOf(s.rand));
        fresh.y = h + fresh.size * .6 + s.rand() * 30 * s.scale;
        s.bubbles[i] = fresh;
      }
    }
    // Bubbles at much the same depth drift apart rather than pass through each other.
    for (let i = 0; i < s.bubbles.length; i++) {
      const a = s.bubbles[i]!;
      for (let j = i + 1; j < s.bubbles.length; j++) {
        const b = s.bubbles[j]!;
        if (Math.abs(a.z - b.z) > .22) continue;
        const dx = b.x - a.x, dy = b.y - a.y, gap = (a.size + b.size) * .56, d = Math.hypot(dx, dy);
        if (d >= gap || d < .01) continue;
        const push = (gap - d) / gap * 40 * s.scale * dt, ux = dx / d, uy = dy / d;
        a.x -= ux * push; a.y -= uy * push; b.x += ux * push; b.y += uy * push;
      }
    }
    s.bubbles.sort((a, b) => a.z - b.z);
    for (const p of s.pops) p.age += dt;
    s.pops = s.pops.filter(p => p.age < POP);
    for (const d of s.drops) {
      d.life += dt / d.span;
      d.vx *= Math.exp(-dt * 3); d.vy *= Math.exp(-dt * 3);
      d.vy += 160 * s.scale * dt;
      d.x += d.vx * dt; d.y += d.vy * dt;
    }
    s.drops = s.drops.filter(d => d.life < 1);
  },
  draw(ctx, s, box, t) {
    const { dpr } = box;
    ctx.globalCompositeOperation = 'lighter';
    for (const b of s.bubbles) {
      const near = b.z > .9, far = b.z < .36;
      const res = near ? 96 : tier(b.size, dpr);
      const skin = film(b.film, res, near ? 3 : 0), light = shine(res, near ? 3 : 0), ls = near ? 3 : 0;
      // Wobble: squash and stretch along a slowly turning axis.
      const wob = b.wob * Math.sin(t * b.wobRate + b.seed) * (b.size > 30 ? 1 : .6);
      const ax = b.axis + t * .3, ca = Math.cos(ax), sa = Math.sin(ax);
      const sx = 1 + wob, sy = 1 - wob;
      // Matrix for: turn to the axis, squash, turn back.
      const m11 = ca * ca * sx + sa * sa * sy, m12 = ca * sa * (sx - sy), m22 = sa * sa * sx + ca * ca * sy;
      const k = b.size / (2 * radius(skin.width - GAP, ls)) * dpr;
      const alpha = near ? .7 : far ? .45 + b.z : 1;
      // The film, turning slowly as its colours swirl.
      const cs = Math.cos(b.swirl), ss = Math.sin(b.swirl);
      ctx.globalAlpha = alpha;
      ctx.setTransform(k * (m11 * cs + m12 * ss), k * (m12 * cs + m22 * ss), k * (m11 * -ss + m12 * cs), k * (m12 * -ss + m22 * cs), dpr * b.x, dpr * b.y);
      const fw = skin.width - GAP;
      ctx.drawImage(skin, 0, 0, fw, fw, -fw / 2, -fw / 2, fw, fw);
      // The light stays put as the film turns.
      const lw = light.width - GAP, kl = b.size / (2 * radius(lw, ls)) * dpr;
      ctx.globalAlpha = alpha * (far ? .7 : 1);
      ctx.setTransform(kl * m11, kl * m12, kl * m12, kl * m22, dpr * b.x, dpr * b.y);
      ctx.globalCompositeOperation = 'source-over';
      ctx.drawImage(light, 0, 0, lw, lw, -lw / 2, -lw / 2, lw, lw);
      ctx.globalCompositeOperation = 'lighter';
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    // Pops: the film flashes, spreads a little and is gone.
    for (const p of s.pops) {
      const k = p.age / POP, fade = (1 - k) * (1 - k);
      const skin = film(p.film, tier(p.size, dpr), 0), fw = skin.width - GAP, size = p.size * (1 + k * .22) * (1 + 2 / p.size);
      const c = Math.cos(p.swirl), sn = Math.sin(p.swirl), u = size / (2 * radius(fw, 0)) * dpr;
      ctx.globalAlpha = fade;
      ctx.setTransform(u * c, u * sn, -u * sn, u * c, dpr * p.x, dpr * p.y);
      ctx.drawImage(skin, 0, 0, fw, fw, -fw / 2, -fw / 2, fw, fw);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.globalAlpha = fade * .3;
      ctx.strokeStyle = 'rgba(235,244,255,1)'; ctx.lineWidth = .8;
      ctx.beginPath(); ctx.arc(p.x, p.y, size / 2, 0, TAU); ctx.stroke();
    }
    const dot = bead();
    for (const d of s.drops) {
      ctx.globalAlpha = hump(Math.min(1, d.life * 1.3 + .3)) * .9;
      const r = d.size * 2;
      ctx.drawImage(dot, 0, 0, 16, 16, d.x - r / 2, d.y - r / 2, r, r);
    }
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = 1;
  },
};
export default bubbles;
