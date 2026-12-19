import { type paint, bark, wood, cream, red, lite, leaf, ink } from './paint.ts';
import {
  type Chronicle,
  type Period,
  type Walker,
  type Layout,
  W,
  H,
  border,
  river,
  width,
  dice,
  turnSeconds,
} from './world.ts';
import type { Sky } from './sky.ts';
const { sin, cos, abs, hypot, PI, floor, max } = Math;
const colors = ['#ff7763', '#ffc147', '#68efe8', '#ffa0c8'];
type Inside = (x: number, y: number, margin?: number) => boolean;
export function environment(pen: ReturnType<typeof paint>, map: Layout, inside: Inside) {
  const { box, line, disk } = pen;
  const dock = map.nodes.filter((n) => n.tag === 'fish')[1]!;
  const { r } = dice(2533);
  const wildlife = Array.from({ length: 92 }, () => ({ x: r(W), y: r(H), phase: r(200) }));
  // Give each drop its own depth, lifetime and landing point on the shared
  // clock. Wind varies across the village, but stays steady through a fall.
  const drops = Array.from({ length: 3300 }, () => ({
    x: r(W + border * 2),
    y: r(H + border * 2),
    phase: r(1000) / 1000,
    flight: 0.65 + r(65) / 100,
    depth: r(100) / 100,
    drift: r(14) / 100,
    density: r(100) / 100,
  }));
  // Rain thickens drop by drop and leans harder as a storm builds.
  function rainfall(time: number, rain: number, storm: number) {
    const count = Math.round(drops.length * rain);
    for (let i = 0; i < count; i++) {
      const d = drops[i]!;
      const clock = time / d.flight + d.phase;
      const cycle = floor(clock);
      const endX = ((d.x + cycle * 593) % (W + border * 2)) - border;
      const endY = ((d.y + cycle * 317) % (H + border * 2)) - border;
      if (!inside(endX, endY, 300)) continue;
      const landing = (cycle + 0.86 - d.phase) * d.flight;
      const gust = sin(endX / 104 - landing * 0.62 + endY / 215);
      const shower = 0.7 + 0.23 * gust + 0.18 * sin(endX / 54 + endY / 86 - landing * 0.84);
      if (d.density > shower) continue;
      const remaining = landing - time;
      if (remaining <= 0) {
        if (d.depth > 0.48 && inside(endX, endY, 4)) {
          const t = -remaining / (0.14 * d.flight);
          for (const side of [-1, 1]) box(endX + side * (0.4 + t * 2), endY - sin(PI * t), 1, 0.6, '#d4f6ff9a');
        }
        continue;
      }
      const slope = 0.14 + 0.32 * storm + d.drift + gust * 0.1;
      const distance = remaining * (95 + d.depth * 104) * (1 + 0.22 * storm);
      const x = endX - slope * distance,
        y = endY - distance;
      if (!inside(x, y, 12)) continue;
      const length = (2 + d.depth * 5) * (1 + 0.3 * storm) * Math.min(1, (clock - cycle) * 8);
      const color = d.depth < 0.35 ? '#b6deff46' : d.depth < 0.75 ? '#c9efff75' : '#ddf6ffab';
      line(x - slope * length, y - length, x, y, color, 0.4 + d.depth * 0.35);
    }
  }
  function ground(period: Period, sky: Sky, time: number, people: Walker[], village?: Chronicle) {
    const { season, event } = period;
    for (const p of people) {
      const { x, y } = p.home;
      // One garden per house: housemates out walking share it.
      if (inside(x, y) && p.resident.home === undefined) {
        const home = village?.homes[p.resident.plot];
        const care = (home?.collection.garden ?? 0) + (home?.collection.flowers ?? 0);
        // Each garden grows on its own cycle, even with the map closed.
        box(x - 29, y - 3, 18, 6, bark);
        box(x - 28, y - 2, 16, 4, '#9a5539');
        for (let j = 0; j < 3; j++) {
          const age = floor(time / turnSeconds) - (home?.born ?? 0);
          const height =
            2 +
            Math.min(3, Math.floor(Math.sqrt(care))) +
            Math.min(Math.max(age, 0), (age + p.resident.seed + j * 2) % 7);
          const u = x - 26 + 6 * j;
          if (season === 'winter') {
            disk(u, y - 3, 3, 1, '#fff');
            continue;
          }
          box(u, y - height, 1, height, leaf);
          box(u - 2, y - height + 1, 2, 2, '#63ba35');
          box(u + 1, y - height + 2, 2, 1, leaf);
          if (height > 4) {
            disk(u, y - height - 1, 1.7, 1.7, colors[(p.resident.seed + j) % 4]!);
            box(u, y - height - 1, 1, 1, cream);
          }
        }
        if (p.plan?.kind === 'birthday') {
          for (let i = 0; i < 3; i++) {
            const u = x + 18 + i * 6 + sin(time + i) * 2,
              v = y - 29 - (i % 2) * 6 + cos(time + i);
            line(x + 21, y, u, v, cream);
            disk(u, v, 4, 5, colors[i]!);
            box(u - 2, v - 3, 1, 2, '#fff');
          }
          box(x + 14, y - 6, 12, 6, '#cb5772');
          box(x + 14, y - 7, 12, 3, cream);
          box(x + 20, y - 11, 1, 4, red);
          disk(x + 20, y - 12, 1, 1, lite);
        }
      }
      if (!p.door || !inside(p.n.x, p.n.y)) continue;
      const u = p.n.x,
        v = p.n.y - 7;
      if (!p.indoors) {
        disk(u, v, 12, 5, '#ffc76060');
        box(u - 5, v - 14, 10, 14, '#ffca5e');
        box(u - 5, v - 14, 10, 9, cream);
        box(u - 5, v - 14, 3, 14, bark);
      } else if (p.plan?.kind === 'sleep') {
        for (let i = 0; i < 2; i++) {
          const h = (time * 4 + i * 8) % 16;
          const a = u + 17 + h / 2,
            b = v - 37 - h;
          box(a, b, 4, 1, ink);
          line(a + 3, b, a, b + 3, ink);
          box(a, b + 3, 4, 1, ink);
        }
      }
    }
    // React to nearby footsteps without depending on which camera is watching.
    for (const [i, { x, y, phase }] of wildlife.entries()) {
      if (!inside(x, y, 90) || abs(x - river(y)) < width(y) + 23) continue;
      const t = time + phase;
      // Each animal has its own nerve, so they slip away one at a time.
      const nerve = ((i * 37) % 100) / 100;
      let a = x + 12 * sin(t * 0.54),
        b = y + 6 * cos(t * 0.81);
      let flight = 0;
      for (const p of people) if (!p.indoors) flight = max(flight, 1 - hypot(a - p.pos.x, b - p.pos.y) / 34);
      if (i % 4 === 0) {
        if (sky.storm > nerve) continue;
        const side = sin(phase) > 0 ? 1 : -1;
        a += side * flight * 17;
        b -= flight * 10;
        disk(a, b, 5, 1, '#38453e55');
        b -= abs(sin(t * 4)) * 3;
        disk(a, b - 3, 4, 3, '#b47752');
        disk(a - side * 4, b - 3, 2, 2, cream);
        disk(a + side * 3, b - 5, 2, 2, '#df996b');
        for (const j of [1, 3]) box(a + j * side, b - 11, 1.5, 5, bark);
        box(a + side * 4, b - 6, 1, 1, ink);
      } else if (i % 4 === 1) {
        a += sin(t * 0.28) * 40;
        b -= flight * 23;
        const wing = 2 * sin(t * 8);
        for (const s of [-1, 1]) line(a, b, a + s * 4, b - wing, ink);
        box(a, b, 2, 1, cream);
      } else if (season !== 'winter' && sky.rain <= nerve * 0.6) {
        b -= 16 * flight;
        const wing = 1 + sin(t * 11) * 0.8;
        for (const s of [-1, 1]) disk(a + s * wing, b, wing * 0.7, 1.4, i % 2 ? cream : '#e898ff');
        box(a, b, 1, 2, ink);
      }
    }
    if (!event) return;
    const { x, y } = event === 'derby' ? dock : map.green;
    if (!inside(x, y, 120)) return;
    if (event === 'festival' || event === 'derby') {
      const start = event === 'derby' ? x - 78 : x - 48;
      const end = start + 96;
      const height = event === 'festival' ? 65 : 54;
      for (const u of [start, end]) {
        box(u - 1, y - height - 1, 3, height, bark);
        box(u, y - height - 2, 1, height, wood);
        disk(u, y - height - 1, 2, 2, lite);
      }
      let v = y - height;
      for (let i = 1; i <= 8; i++) {
        const u = start + 12 * i,
          h = y - height + sin((PI * i) / 8) * 9;
        line(u - 12, v, u, h, ink);
        v = h;
        if (i === 8) break;
        const color = colors[i % 4]!;
        if (event === 'derby') {
          for (let j = 0; j < 6; j++) box(u - 3 + j * 0.5, h + j + 1, 7 - j, 1, color);
        } else {
          disk(u, h + 6, 9, 10, '#ffd85035');
          disk(u, h + 6, 4, 5, color);
          box(u - 3, h, 7, 2, bark);
          box(u - 3, h + 10, 7, 2, bark);
          box(u - 1, h + 3, 3, 6, cream);
          box(u, h + 12, 1, 3, lite);
        }
      }
    }
    if (event === 'bonfire') {
      disk(x, y, 22, 10, '#fa913b44');
      for (let i = 0; i < 10; i++)
        disk(x + cos((i * PI) / 5) * 11, y + sin((i * PI) / 5) * 5, 3, 2, i % 2 ? '#987376' : '#6a5360');
      for (const s of [-1, 1]) line(x + 7 * s, y - 3, x - 7 * s, y + 1, bark, 3);
      for (let i = -6; i <= 6; i++) {
        const h = (8 - abs(i)) * (2 + 0.6 * sin(time * 8 + i));
        box(x + i, y - h, 1, h, '#ff702b');
        box(x + i, y - h * 0.69, 1, h * 0.69, '#ffc238');
        box(x + i, y - h * 0.36, 1, h * 0.36, cream);
      }
    }
    if (event === 'merchant') {
      const { x, y } = map.cart;
      for (const s of [-1, 1]) {
        disk(x + 10 * s, y, 5, 5, ink);
        disk(x + 10 * s, y, 3, 3, wood);
        disk(x + 10 * s, y, 1, 1, lite);
        box(x + 13 * s, y - 24, 2, 20, bark);
      }
      box(x - 16, y - 12, 33, 9, bark);
      box(x - 15, y - 10, 31, 6, wood);
      for (let i = -3; i <= 3; i++) {
        box(x + i * 5 - 2, y - 27, 5, 8, i % 2 ? red : cream);
        disk(x + i * 5, y - 20, 2, 2, i % 2 ? red : cream);
        disk(x + i * 4, y - 13 + sin(time + i), 2, 2, colors[(i + 3) % 4]!);
      }
      disk(x, y - 16, 5, 5, '#ffd59c');
      box(x - 6, y - 20, 13, 3, '#5c416c');
      for (const s of [-1, 1]) box(x + s * 2, y - 16, 1, 2, ink);
    }
    if (event === 'visitor') {
      const u = x + sin(time * 0.6) * 17,
        v = y - 10 + cos(time * 2) * 5;
      disk(u, y, 6, 2, '#31534762');
      disk(u, v, 15, 15, '#94fff867');
      for (const s of [-1, 1]) line(u + s * 3, v - 5, u + s * 7, v - 10, '#b4ffef', 2);
      disk(u, v, 7, 7, '#6ae5cd');
      disk(u, v - 1, 6, 5, '#dbfff0');
      for (const s of [-1, 1]) box(u + s * 3, v - 1, 1, 2, '#295b67');
      disk(u + 1, v - 8, 2, 1, leaf);
    }
  }
  // A thin band of sky above the treetops. Use fractions of the viewport
  // so zooming in on a cottage never enlarges a distant star.
  function shootingStars(time: number, left: number, top: number, w: number, h: number) {
    const unit = Math.min(w / 850, h / 480);
    const alpha = (color: string, opacity: number) =>
      color +
      Math.round(255 * Math.min(1, max(0, opacity)))
        .toString(16)
        .padStart(2, '0');
    const veil = h * 0.36;
    for (let i = 0; i < 48; i++) {
      const t = i / 48;
      box(left, top + veil * t, w + 1, veil / 48, alpha('#101339', 0.87 * (1 - t) ** 1.6));
    }
    const field = dice(4217);
    for (let i = 0; i < 85; i++) {
      const u = field.random(),
        v = field.random();
      const x = left + ((w * u - left * 0.025 + w * 10) % w),
        y = top + v * h * 0.23;
      const glow = (1 - v * v) * (0.62 + 0.32 * sin(i + time * 1.6));
      const color = alpha('#e1ebff', glow);
      box(x, y, unit * 1.3, unit * 1.3, color);
      if (i % 13 === 0) {
        box(x - 1.5 * unit, y, 4 * unit, unit, color);
        box(x, y - 1.5 * unit, unit, 4 * unit, color);
      }
    }
    // Each streak has a brief bright head and a fine tapered trail.
    const cycle = floor(time / 1.65);
    for (let i = cycle - 1; i <= cycle; i++) {
      const seed = Math.imul(i, 0x45d9f3b);
      const rng = dice(seed ^ (seed >>> 16));
      const elapsed = time - i * 1.65 - rng.random() * 0.55;
      const t = elapsed / (0.57 + rng.random() * 0.38);
      if (t < 0 || t > 1.4) continue;
      const x = left + w * (0.33 + rng.random() * 0.64);
      const y = top + h * (0.008 + rng.random() * 0.057);
      const dx = (126 + rng.random() * 118) * unit,
        dy = (38 + rng.random() * 40) * unit;
      const length = 0.24 + rng.random() * 0.14;
      const fade = (p: number) => Math.min(1, p * 5, (1 - p) * 3.4);
      for (let j = 0; j < 48; j++) {
        const f = j / 48,
          p = t - f * length;
        if (p <= 0 || p >= 1) continue;
        const a = x - p * dx,
          b = y + p * dy;
        const brightness = fade(p) * (1 - f) ** 1.8;
        const thickness = (1.45 - f) * unit;
        box(a, b, (dx * length) / 48 + unit * 0.3, thickness, alpha('#b8edff', brightness));
        if (j % 7 === 0) box(a, b + unit * sin(j) * 3, unit, unit, alpha('#ffe9ba', brightness * 0.72));
      }
      if (t < 1) {
        const a = x - t * dx,
          b = y + t * dy,
          light = fade(t);
        for (let j = 1; j <= 3; j++) {
          const radius = unit * j * 1.8;
          disk(a, b, radius, radius, alpha('#83daff', light * 0.13));
        }
        const c = alpha('#fff9da', light);
        box(a - unit * 2, b, unit * 5, unit, c);
        box(a, b - unit * 2, unit, unit * 5, c);
        box(a - unit * 0.6, b - unit * 0.6, unit * 2.2, unit * 2.2, c);
      }
    }
  }
  function air(period: Period, sky: Sky, time: number, left: number, top: number, w: number, h: number) {
    const { event, season } = period;
    const g = pen.g;
    const veil = (color: string, alpha: number) => {
      if (alpha <= 0.002) return;
      g.globalAlpha = Math.min(1, alpha);
      box(left, top, w + 1, h + 1, color);
      g.globalAlpha = 1;
    };
    // Gathering clouds dim the light before the first drops; a storm darkens further.
    veil('#335073', 0.196 * Math.min(1, sky.cloud / 0.7) * (1 - sky.storm));
    veil('#182044', 0.384 * sky.storm);
    if (sky.fog > 0.002) {
      veil('#eef8ff', 0.208 * sky.fog);
      g.globalAlpha = sky.fog;
      for (let i = 0; i < 76; i++) {
        const x = ((i * 371 + time * 7) % (W + 320)) - 160,
          y = ((i * 257) % H) + 10 * sin(time * 0.2 + i);
        if (inside(x, y, 150)) disk(x, y, 137, 13, '#f1faff24');
      }
      g.globalAlpha = 1;
    }
    // Lightning is rare as a storm arrives and regular once it is overhead.
    if (sky.storm > 0.3 && time % 13 < 0.36 && dice(floor(time / 13) * 7919 + 17).random() < (sky.storm - 0.3) / 0.7) {
      let x = left + w * (0.25 + 0.2 * (floor(time / 13) % 3)),
        y = top;
      const random = dice(floor(time / 13));
      for (let i = 0; i < 8; i++) {
        const u = x + (i % 2 ? 1 : -1) * (random.r(15) + 3),
          v = y + h * 0.035;
        line(x, y, u, v, '#d9d4ff55', 3);
        line(x, y, u, v, '#e6f8ffda');
        x = u;
        y = v;
      }
    }
    if (sky.rain > 0.002) rainfall(time, sky.rain, sky.storm);
    const flakes = Math.round(920 * sky.snow),
      leaves = Math.round(300 * sky.wind * (1 - sky.storm));
    for (let i = 0; i < flakes; i++) {
      const x = ((i * 379 + time * 11) % W) + sin(i + time * 2) * 4;
      const y = ((i * 223 + time * 19) % H) + 4 * cos(i + time * 3);
      if (inside(x, y, 8)) box(x, y, (i % 2) + 1, (i % 2) + 1, '#ffffffce');
    }
    for (let i = 0; i < leaves; i++) {
      const x = ((i * 379 + time * 82) % W) + sin(i + time * 2) * 4;
      const y = ((i * 223 + time * 8) % H) + 4 * cos(i + time * 3);
      if (!inside(x, y, 8)) continue;
      box(x, y, 3, 1, season === 'autumn' ? '#ff8b31' : season === 'spring' ? '#ffe0da' : '#f5ffbd');
      box(x + 1, y - 1, 2, 1, '#fcffdbab');
    }
    if (event === 'bonfire') {
      const { x, y } = map.green;
      disk(x, y - 8, 27, 21, '#ffae4630');
      for (let i = 0; i < 13; i++) {
        const d = (time * 17 + 7 * i) % 32;
        box(x + sin(time * 3 + i) * 6, y - 5 - d, 1.3, 1.6, d > 20 ? '#ff9a3b' : cream);
      }
    }
    if (event === 'festival') {
      for (let i = 1; i < 8; i++) {
        const u = map.green.x - 48 + i * 12,
          v = map.green.y - 59 + sin((PI * i) / 8) * 9;
        disk(u, v, 8, 9, '#ffd76039');
        disk(u, v, 4, 5, colors[i % 4] + 'b5');
        box(u - 1, v - 3, 3, 6, cream);
        box(u, v + 6, 1, 3, lite);
      }
    }
    if (event === 'meteors') shootingStars(time, left, top, w, h);
    if (event === 'festival') {
      for (let i = 0; i < 3; i++) {
        const clock = time * 0.55 + i * 0.43,
          t = clock % 1;
        const { r } = dice(Math.imul(floor(clock), 33581) + i * 337);
        const x = left + w * (0.14 + r(72) / 100),
          y = top + h * (0.08 + r(28) / 100);
        if (t < 0.22) {
          box(x, y + (0.22 - t) * 200, 1.4, 5, cream);
        } else if (t < 0.87) {
          const f = (t - 0.22) / 0.65,
            c = colors[r(4)]!;
          for (let j = 0; j < 16; j++) {
            const a = (j * PI) / 8,
              d = (1 - (1 - f) ** 3) * (j % 2 ? 19 : 32);
            const u = x + d * cos(a),
              v = y + d * sin(a) + 15 * f * f;
            if (f < 0.66) line(u, v, u - 3 * cos(a), v - 3 * sin(a), c);
            box(u, v, 2 - f, 2 - f, j % 2 ? cream : c);
          }
        }
      }
    }
  }
  return { ground, air, dock };
}
