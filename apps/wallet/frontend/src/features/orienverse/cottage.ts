import { cottagePlan, type Bay } from './cottagePlan.ts';
import { paint, ink, wood, bark, cream, lite, red } from './paint.ts';
import { daylight, dice, type Walker, type Period, type Activity } from './world.ts';
import type { Coat } from './sprites.ts';
import { skies, type Sky } from './sky.ts';

// Blend two #rrggbb colours.
function mix(a: string, b: string, t: number) {
  const c = (s: string, i: number) => parseInt(s.slice(i, i + 2), 16);
  return (
    '#' +
    [1, 3, 5].map((i) => Math.round(c(a, i) + (c(b, i) - c(a, i)) * t).toString(16).padStart(2, '0')).join('')
  );
}

const { min, round, sin, cos, abs } = Math;
const styles = ['garden', 'stars', 'kitchen', 'library', 'music', 'studio'] as const;
const palettes = [
  ['#417461', '#77a955', '#cae888', '#d8b770'],
  ['#494582', '#7770ba', '#c49bd9', '#8c85a7'],
  ['#9e4141', '#d95a40', '#ff9e57', '#e8ad66'],
  ['#306278', '#399791', '#8dcead', '#b99a79'],
  ['#8e4265', '#cf6784', '#ffa886', '#e0a176'],
  ['#375991', '#538fc7', '#87d4dc', '#dfb784'],
] as const;

const interiors = new WeakMap<Walker['resident'], ReturnType<typeof cottagePlan>>();

// A cutaway drawn on the same clock and from the same coats as the map.
export function cottage(
  g: CanvasRenderingContext2D,
  coats: Map<number, Coat>,
  host: Walker,
  people: Walker[],
  period: Period,
  time: number,
  ratio: number,
  collection: Partial<Record<Activity, number>> = {},
  touch = false,
  weather: Sky = skies[period.weather],
) {
  let plan = interiors.get(host.resident);
  if (!plan) {
    plan = cottagePlan(host.resident);
    interiors.set(host.resident, plan);
  }
  const { wallpaper, wood: floorStyle, panes, quilt, readingSeat, seats } = plan;
  const { width, height, bays, bed, rug, bench } = plan;
  // Leave the room clear of the resident card below it, or beside it on a
  // rotated phone. The photo pass uses the full view without the controls.
  const vw = g.canvas.width / ratio,
    vh = g.canvas.height / ratio;
  const beside = touch && vw > vh && vh <= 516;
  const side = beside ? min(310, vw * 0.38) + 10 : 0;
  const above = touch ? 60 : 59;
  const below = touch ? (beside ? 84 : min(236, vh * 0.43)) : 91;
  const scale = ratio * min((vw - side - 36) / (width + 10), (vh - above - below) / (height + 10));
  if (scale <= 0) return;
  const { box, disk, line, pixel } = paint(g, scale);
  const { seed, decor, friends } = host.resident;
  const style = decor ?? styles[seed % styles.length]!;
  const [deep, mid, pale, wall] = palettes[styles.indexOf(style)]!;
  const { r, pick } = dice(seed);
  const night = daylight(time) < 0.4;
  const occupants = people.filter((p) => p.indoors && p.n === host.home);
  const sleeping = occupants.find((p) => p.plan?.kind === 'sleep');
  g.save();
  g.setTransform(1, 0, 0, 1, 0, 0);
  g.fillStyle = '#161124ce';
  g.fillRect(0, 0, g.canvas.width, g.canvas.height);
  const left = round(((vw + side) * ratio) / 2 - pixel(width / 2)),
    top = round(((vh + above - below) * ratio) / 2 - pixel(height / 2));
  g.translate(left, top);
  const faces: { plot: number; x: number; y: number; half: number }[] = [];
  function frame(x: number, y: number, w: number, h: number, color: string, border = ink) {
    box(x - 1, y - 1, w + 2, h + 2, border);
    box(x, y, w, h, color);
  }
  function beam(x: number, y: number, w: number, h: number) {
    frame(x, y, w, h, bark);
    box(x, y, w - 1, h - 1, wood);
    box(x, y, w - 1, 1, '#f7a35a');
  }
  function pot(x: number, y: number, k: number) {
    disk(x, y, 7, 2, '#4a223966');
    frame(x - 4, y - 6, 9, 6, '#c65338');
    box(x - 5, y - 7, 11, 2, lite);
    box(x - 3, y - 5, 2, 4, '#f98a4b');
    for (let i = -2; i <= 2; i++) {
      const u = x + i * (k + 1),
        v = y - 10 - k * 3 + abs(i) * 2;
      line(x, y - 7, u, v, '#295945');
      disk(u, v, 2 + k, 3, i % 2 ? '#369562' : '#296c59');
      disk(u - 1, v - 1, 1 + k, 1, '#92ce5b');
      if (style === 'garden') disk(u + 1, v - 3, 1, 1, '#ffad8b');
    }
  }
  function books(x: number, y: number, n: number) {
    const { r, pick } = dice(seed + x);
    for (let i = 0; i < n; i++) {
      const h = 6 + r(6);
      frame(x + i * 4, y - h, 3, h, pick([mid, red, '#519d84', '#e69b41', '#7186b6']));
      box(x + i * 4, y - h + 2, 3, 1, cream);
    }
  }
  function portrait(plot: number, x: number, y: number, width: number, flip = false, asleep = false) {
    const c = coats.get(plot);
    if (!c?.frame) return;
    const live = width > 20;
    const f = (asleep || (live && (time + plot * 3) % 5 < 0.14)) && c.blink ? c.blink : c.frame;
    if (live) faces.push({ plot, x, y: y - (c.height * width) / 80, half: width * 0.34 });
    g.save();
    g.translate(pixel(x), pixel(y));
    g.scale(flip ? -1 : 1, 1);
    g.drawImage(f.close, -pixel(width / 2), -pixel((width * 35) / 40), pixel(width), pixel(width));
    g.restore();
  }
  const planks = [
    ['#c47a4c', '#b96743', '#bc7045', '#d1854d'],
    ['#ad6246', '#aa5845', '#a85542', '#b96951'],
    ['#cb8852', '#c58047', '#da975a', '#d59058'],
  ][floorStyle]!;

  function shell(b: Bay) {
    const { left: x, top: y, width: w, floor, bottom } = b;
    frame(x, y, w, bottom - y, ink);
    box(x + 2, y + 4, w - 4, floor - y, wall);
    for (let u = x + 5; u < x + w - 5; u += 8) {
      if (wallpaper !== 1) box(u, y + 5, 2, floor - y - 8, '#fff2b524');
      for (let v = y + 12; v < floor - 9; v += 10) {
        if (wallpaper === 2) box(u, v, 1, 3, '#87483042');
        else {
          box(u + 2, v, 3, 1, '#733e573d');
          box(u + 3, v - 1, 1, 3, '#733e573d');
          if (wallpaper === 1) box(u + 3, v, 1, 1, cream);
        }
      }
    }
    // Cut the boards at each bay's real end, including the short last row.
    box(x + 2, floor, w - 4, bottom - floor - 3, bark);
    let odd = false;
    for (let v = floor; v < bottom - 5; v += 8) {
      for (let u = x + 2 - (odd ? 20 : 0); u < x + w - 2; u += 40) {
        const a = Math.max(x + 2, u);
        const len = min(u + 39, x + w - 2) - a;
        if (len <= 0) continue;
        box(a, v, len, min(7, bottom - 5 - v), pick(planks));
        box(a, v, len, 1, '#ffc073a3');
        if (len > 15 && v + 5 < bottom - 5) {
          box(a + 1, v + 4, 1, 1, bark);
          box(a + 3 + r(4), v + 3, 3 + r(6), 1, '#96453352');
        }
      }
      odd = !odd;
    }
    beam(x + 2, floor - 7, w - 4, 6);
    beam(x + 1, y + 1, w - 2, 6);
    for (const u of [x + 1, x + w - 6]) beam(u, y + 7, 5, floor - y - 8);
    beam(x + 1, bottom - 5, w - 2, 4);
    // Small brass pins and corner braces.
    for (const dir of [-1, 1]) {
      const u = dir === 1 ? x + 3 : x + w - 5;
      line(u, y + 17, u + dir * 10, y + 7, bark, 2);
      box(u, y + 3, 1.5, 1.5, lite);
    }
  }

  function view(b: Bay) {
    const x = b.left + 13,
      y = b.top + 16,
      w = b.width - 26,
      h = b.floor - y - 15;
    const grey = Math.min(1, Math.max(weather.cloud / 0.7, weather.fog));
    const sky = night ? '#35365e' : mix('#8fdaec', '#788bac', grey);
    frame(x - 2, y - 2, w + 4, h + 4, bark);
    box(x, y, w, h, sky);
    if (night || (grey < 0.45 && weather.snow < 0.3)) {
      disk(x + w * 0.69, y + 11, 6, 6, cream);
      if (night) disk(x + w * 0.69 - 2, y + 9, 5, 5, sky);
    }
    const crown = night
      ? '#1b4052'
      : period.season === 'winter'
        ? '#f4fcff'
        : period.season === 'autumn'
          ? '#e38845'
          : '#5d9e56';
    for (let u = x + 5; u < x + w - 3; u += 10) {
      disk(u, y + h - 7, 6, 6, crown);
      disk(u - 1, y + h - 10, 4, 4, '#fffbd538');
    }
    const rain = Math.round(26 * Math.min(1, weather.rain / 0.65) + 14 * weather.storm),
      flakes = Math.round(26 * weather.snow);
    if (rain + flakes > 0) {
      const drops = dice(seed + 7919);
      for (let i = 0; i < rain + flakes; i++) {
        const snow = i >= rain;
        const length = snow ? 1 : 2 + drops.r(3);
        const v = (drops.r(h) + time * (snow ? 6 + drops.r(6) : 21 + drops.r(23))) % (h - 5);
        const u = (drops.r(w) + (snow ? 0 : v * 0.18)) % (w - 5);
        line(
          x + 2 + u,
          y + 1 + v,
          x + 2 + u + (snow ? 0 : 0.7),
          y + v + length,
          drops.pick(['#fffaf065', '#fffaf0aa']),
        );
      }
    }
    for (let j = 1; j < panes; j++) box(x + round((w * j) / panes) - 1, y, 3, h, bark);
    box(x, y + round(h * 0.46), w, 2, bark);
    for (const u of [x - 4, x + w - 6]) {
      box(u, y - 1, 10, h + 2, deep);
      box(u + 2, y, 6, h, mid);
      box(u + 5, y, 2, h, pale);
      box(u - 1, y + h * 0.62, 12, 3, lite);
    }
    beam(x - 5, y + h, w + 10, 4);
    pot(x + 10, y + h, 0);
    if (style === 'garden') pot(x + w - 10, y + h, 1);
  }
  function gallery(b: Bay) {
    const portraits = friends?.length ? friends.slice(0, 2).map((f) => f.plot) : [host.resident.plot];
    const spacing = min(34, (b.width - 34) / 2);
    const y = b.top + 24;
    portraits.forEach((plot, i) => {
      const x = b.center + spacing * (i - (portraits.length - 1) / 2);
      // Frame both friends together. The bond and the subjects are
      // resolved by the Market on every visit, including after a block.
      const pair = plot !== host.resident.plot;
      const radius = pair ? 15 : 10;
      frame(x - radius, y, radius * 2, 22, bark);
      frame(x - radius + 2, y + 2, radius * 2 - 4, 18, pale, lite);
      box(x - radius + 2, y + 14, radius * 2 - 4, 6, '#78af65');
      disk(x + radius - 6, y + 6, 2, 2, cream);
      if (pair) portrait(host.resident.plot, x - 6, y + 18, 18);
      portrait(plot, x + (pair ? 6 : 0), y + 18, 18, pair);
      if (pair) {
        box(x - 2, y + 3, 2, 2, red);
        box(x + 1, y + 3, 2, 2, red);
        box(x - 1, y + 5, 3, 1, red);
        box(x, y + 6, 1, 1, red);
      }
    });
    beam(b.center - 29, y + 25, 58, 3);
    if (portraits.length === 1 && !friends?.length) {
      pot(b.center - 21, y + 25, 0);
      books(b.center + 15, y + 24, 3);
    }
  }
  function hearth(b: Bay) {
    const x = b.center,
      y = b.floor + 5;
    disk(x, y, 33, 5, '#471d3655');
    frame(x - 25, y - 29, 50, 29, bark);
    for (let row = 0; row < 5; row++)
      for (let i = 0; i < 5; i++) box(x - 24 + 10 * i, y - 28 + 5 * row, 9, 4, pick(['#995046', '#c76d4f', '#b25c44']));
    frame(x - 13, y - 20, 26, 20, ink);
    beam(x - 29, y - 32, 58, 4);
    beam(x - 20, y - 1, 40, 3);
    disk(x, y - 4, 25, 14, '#ffb53625');
    for (let i = 0; i < 17; i++) {
      const h = 3 + abs(sin(time * 3 + i * 0.6)) * 7 + 3 * sin(i * 0.2);
      box(x - 8 + i, y - 2 - h, 1, h, '#ff7428');
      box(x - 8 + i, y - 2 - h * 0.6, 1, h * 0.6, '#ffd04e');
    }
    for (const u of [x - 13, x + 4]) box(u, y - 3, 10, 2, bark);
    if (style === 'library' || style === 'studio') books(x - 23, y - 33, 12);
    else if (style === 'garden') for (const dx of [-18, 0, 18]) pot(x + dx, y - 32, 1);
    else if (style === 'stars') {
      for (let i = 0; i < 12; i++) disk(x - 24 + r(49), y - 55 + r(17), 1, 1, cream);
      disk(x, y - 45, 7, 7, deep);
      line(x - 12, y - 41, x + 12, y - 49, lite, 2);
      disk(x + 2, y - 49, 2, 1, pale);
    } else if (style === 'music') {
      for (const dx of [-17, 0, 17]) {
        disk(x + dx, y - 42, 7, 7, ink);
        disk(x + dx, y - 42, 3, 3, dx ? red : pale);
      }
    } else {
      for (let i = 0; i < 4; i++) {
        const u = x - 23 + i * 13;
        frame(u, y - 45, 8, 11, i % 2 ? cream : mid);
        box(u - 1, y - 47, 10, 3, bark);
        box(u + 1, y - 42, 6, 4, lite);
      }
    }
    if (b.width > 110) {
      pot(x - 42, y, 2);
      books(x + 34, y, 4);
    }
  }
  function lights(b: Bay) {
    const count = round(b.width / 12);
    const step = (b.width - 8) / count;
    let v = b.top + 6;
    for (let i = 1; i <= count; i++) {
      const u = b.left + 4 + i * step,
        y = b.top + 6 + sin((i * Math.PI) / count) * 7;
      line(u - step, v, u, y, ink);
      v = y;
      if (i % 2 && i < count) {
        disk(u, y + 2, 4, 4, '#ffec8344');
        disk(u, y + 1, 1.5, 2, i % 3 ? cream : pale);
      }
    }
  }
  function bedroom(b: Bay) {
    const { x, y, lampX: u } = bed;
    disk(x, y, 37, 5, '#57284460');
    for (const dx of [-34, 30]) beam(x + dx, y - 50, 5, 52);
    frame(x - 29, y - 43, 59, 40, bark);
    frame(x - 27, y - 39, 55, 32, cream);
    frame(x - 17, y - 37, 34, 12, '#fffbe0', '#e1aa77');
    if (sleeping) {
      portrait(sleeping.resident.plot, x, y - 17 + sin(time * 2) * 0.65, 44, false, true);
      for (let i = 0; i < 2; i++) {
        const d = (time * 5 + i * 11) % 22;
        const a = x + 11 + d * 0.5,
          v = y - 48 - d;
        box(a, v, 4, 1, cream);
        line(a + 3, v, a, v + 3, cream);
        box(a, v + 3, 4, 1, cream);
      }
    }
    frame(x - 28, y - 22, 57, 17, mid);
    for (let i = 0; i < 7; i++)
      for (let j = 0; j < 2; j++) {
        const a = x - 27 + i * 8,
          v = y - 21 + j * 7;
        if (quilt === 0) {
          if ((i + j) % 2 === 0) box(a, v, 8, 7, deep);
        } else if (quilt === 1) {
          for (let k = -2; k <= 2; k++) box(a + 1 + abs(k), v + 3 + k, 5 - abs(k) * 2, 1, j ? pale : deep);
        } else {
          box(a, v, 3, 7, deep);
          box(a + 4, v, 1, 7, pale);
        }
      }
    box(x - 28, y - 23, 57, 3, pale);
    beam(x - 33, y - 5, 68, 4);
    frame(u - 9, y - 28, 19, 18, wood);
    beam(u - 11, y - 29, 23, 3);
    disk(u, y - 19, 2, 2, lite);
    box(u - 1, y - 43, 3, 14, bark);
    disk(u, y - 44, 15, 15, '#ffd06342');
    for (let j = 0; j < 9; j++) box(u - 5 - j * 0.45, y - 48 + j, 11 + j * 0.9, 1, j === 8 ? bark : cream);
    pot(u, b.bottom - 9, 0);
  }

  function sittingRoom() {
    const { x, y, radius, shape } = rug;
    const together = occupants.length > 1;
    for (const [border, color] of [
      [0, ink],
      [2, deep],
      [6, pale],
      [8, mid],
      [11, deep],
    ] as const) {
      const a = radius - border,
        h = 28 - border * 0.45;
      if (shape === 'oval') disk(x, y, a, h, color);
      else if (shape === 'runner') box(x - a, y - h, 2 * a, 2 * h, color);
      else {
        for (let k = -round(h); k <= round(h); k++) {
          const half = a * (1 - (0.56 * abs(k)) / h);
          box(x - half, y + k, half * 2, 1, color);
        }
      }
    }
    if (shape === 'oval')
      for (let i = 0; i < 26; i++) {
        disk(x + cos((i * Math.PI) / 13) * (radius - 8), y + sin((i * Math.PI) / 13) * 24, 1, 1, pale);
      }
    else
      for (const dir of [-1, 1])
        for (let i = -3; i <= 3; i++) {
          const u = x + i * (shape === 'runner' ? 13 : 7);
          box(u - 1, y + dir * 24 - 1, 3, 3, cream);
          box(u, y + dir * 24 - 2, 1, 5, pale);
        }
    for (const [i, p] of occupants.entries()) {
      if (p === sleeping) continue;
      const seat = together ? i : readingSeat;
      const { x: u, y: v } = seats[seat]!;
      disk(u, v, 12, 3, '#25193355');
      portrait(p.resident.plot, u, v + sin(time * 2 + i) * 0.8, 51, seat === 1);
      if (!together)
        for (const dir of [-1, 1]) {
          line(u, v - 4, u + dir * 10, v - 8, deep, 4);
          line(u, v - 5, u + dir * 10, v - 9, cream, 2);
        }
    }
    for (const dx of [-12, 10]) beam(x + dx, y + 5, 3, 9);
    disk(x, y + 5, 18, 6, bark);
    disk(x, y + 2, 18, 6, '#edaa63');
    for (const d of [-9, 9]) {
      const sip = together ? Math.max(0, sin(time * 1.6 + (d < 0 ? 0 : Math.PI))) ** 4 : 0;
      const cup = x + d * (1 + sip * 1.4),
        level = y - 3 - sip * 8;
      box(cup - 3, level, 6, 6, cream);
      box(cup - 2, level, 4, 2, bark);
      if (together)
        for (let j = 0; j < 3; j++) {
          const v = (j * 4 + time * 5) % 12;
          box(cup + sin(v * 0.6), level - 2 - v, 2, 2, '#fff3ddaa');
        }
    }
    disk(x, y + 1, 5, 3, cream);
    disk(x, y, 3, 2, red);
    if (together) {
      const v = y - 31 + sin(time * 2) * 2;
      disk(x, v, 7, 6, cream);
      for (const d of [-2, 2]) disk(x + d, v - 1, 1.7, 1.5, red);
      for (let i = 0; i < 4; i++) box(x - 3 + i, v + i, 7 - 2 * i, 1, red);
    }
  }

  function workshop(b: Bay) {
    const { x, y } = bench;
    const side = x < b.center ? 1 : -1;
    const hobbies = {
      music: 'music',
      garden: 'garden',
      stars: 'meteors',
      studio: 'flowers',
      library: 'mill',
      kitchen: 'bakery',
    } as const;
    const finds = collection[hobbies[style]] ?? 0;
    if (collection.derby || collection.festival || finds) {
      const u = b.center,
        v = b.floor + 10;
      beam(u - 33, v, 66, 4);
      if (collection.derby) {
        const gold = collection.derby > 2 ? '#ffbd36' : lite;
        for (const d of [-1, 1]) disk(u - 22 + d * 5, v - 10, 3, 3, wood);
        frame(u - 27, v - 14, 11, 8, gold);
        box(u - 23, v - 6, 3, 5, gold);
        box(u - 27, v - 2, 11, 2, bark);
        box(u - 26, v - 13, 2, 5, cream);
      }
      if (collection.festival) {
        for (let j = 0; j < min(2, collection.festival); j++) {
          const a = u + 16 + j * 11;
          disk(a, v - 8, 4, 6, red);
          box(a - 2, v - 12, 4, 8, '#ff9451');
          box(a - 3, v - 14, 7, 2, bark);
          box(a - 3, v - 3, 7, 2, bark);
          box(a, v - 10, 1, 4, cream);
        }
      }
      // A growing set of pressed flowers, records, star charts, etc.
      for (let j = 0; j < min(3, Math.ceil(Math.sqrt(finds))); j++) {
        const a = u - 9 + j * 8;
        frame(a - 3, v - 9, 7, 9, cream);
        if (style === 'music') {
          disk(a, v - 5, 3, 3, ink);
          box(a, v - 5, 1, 1, lite);
        } else if (style === 'stars') {
          box(a - 2, v - 8, 5, 7, deep);
          box(a - 1, v - 5, 3, 1, cream);
          box(a, v - 7, 1, 5, cream);
        } else if (style === 'kitchen') disk(a, v - 5, 2, 2, wood);
        else if (style === 'library') {
          box(a - 2, v - 8, 5, 7, mid);
          box(a - 1, v - 7, 3, 1, lite);
        } else {
          box(a, v - 5, 1, 4, '#318551');
          disk(a, v - 6, 2, 2, j % 2 ? mid : red);
          box(a, v - 6, 1, 1, lite);
        }
      }
    }
    pot(x + side * 34, y - 4, 2);
    frame(x - 22, y - 22, 45, 22, bark);
    beam(x - 24, y - 24, 49, 4);
    for (const dx of [-20, 2]) {
      frame(x + dx, y - 18, 18, 15, wood);
      box(x + dx + 7, y - 14, 4, 2, lite);
    }
    if (style === 'music') {
      frame(x - 21, y - 37, 41, 14, deep);
      for (let j = 0; j < 10; j++) {
        box(x - 20 + j * 4, y - 32, 3, 8, cream);
        if (j % 3) box(x - 21 + j * 4, y - 32, 2, 4, ink);
      }
    } else if (style === 'stars') {
      for (const s of [-1, 1]) line(x - 3, y - 36, x - 3 + s * 9, y - 25, bark, 2);
      line(x - 15, y - 34, x + 9, y - 45, deep, 6);
      line(x + 3, y - 45, x + 7, y - 37, lite, 3);
    } else if (style === 'studio') {
      frame(x - 13, y - 47, 24, 21, cream);
      disk(x + 4, y - 41, 3, 3, lite);
      for (let i = 0; i < 21; i++) box(x - 11 + i, y - 32 + sin(i * 0.4) * 2, 1, 4, mid);
      box(x - 16, y - 26, 31, 2, wood);
    } else if (style === 'garden') {
      pot(x - 11, y - 24, 1);
      pot(x + 11, y - 24, 2);
    } else if (style === 'kitchen') {
      disk(x - 5, y - 29, 9, 5, lite);
      for (let i = 0; i < 3; i++) line(x - 12 + i * 5, y - 32, x - 9 + i * 5, y - 28, bark);
      frame(x + 10, y - 34, 7, 9, cream);
      box(x + 9, y - 35, 9, 2, red);
    } else books(x - 19, y - 24, 10);
  }
  for (const b of bays) shell(b);
  // Join neighboring floors with a timber threshold along their shared edge.
  for (const [i, b] of bays.entries()) {
    const prev = bays[i - 1];
    if (!prev) continue;
    const y = Math.max(prev.floor, b.floor);
    const length = min(prev.bottom, b.bottom) - 5 - y;
    box(b.left - 2, y, 4, length, planks[0]!);
    box(b.left - 1, y, 1, length, '#ffc073a3');
    for (const v of [y + 2, y + length - 3]) box(b.left, v, 1, 1, bark);
  }
  for (const b of bays) {
    if (b.wall === 'window') view(b);
    else if (b.wall === 'gallery') gallery(b);
    else hearth(b);
    lights(b);
    if (b.area === 'bedroom') bedroom(b);
    else if (b.area === 'lounge') sittingRoom();
    else workshop(b);
    if (night) box(b.left, b.top, b.width, b.bottom - b.top, '#351c561f');
  }
  g.restore();
  return (screenX: number, screenY: number) => {
    const x = (screenX * ratio - left) / scale,
      y = (screenY * ratio - top) / scale;
    return faces.find((f) => abs(x - f.x) < f.half && abs(y - f.y) < f.half)?.plot;
  };
}
