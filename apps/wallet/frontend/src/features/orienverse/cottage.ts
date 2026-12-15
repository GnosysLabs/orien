import { paint, ink, wood, bark, cream, lite, red } from './paint.ts';
import { daylight, dice, type Walker, type Period } from './world.ts';
import type { Coat } from './sprites.ts';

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

// A cutaway drawn on the same clock and from the same coats as the map.
export function cottage(
  g: CanvasRenderingContext2D,
  coats: Map<number, Coat>,
  host: Walker,
  people: Walker[],
  period: Period,
  time: number,
  ratio: number,
) {
  const scale = min((g.canvas.width - 30 * ratio) / 290, (g.canvas.height - 150 * ratio) / 158);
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
  const left = round(g.canvas.width / 2 - pixel(140)),
    top = round(g.canvas.height / 2 - pixel(75) - 16 * ratio);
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
  // Timber frame, wallpaper and staggered plank flooring.
  frame(0, 3, 280, 148, ink);
  box(4, 7, 272, 74, wall);
  for (let x = 7; x < 277; x += 8) {
    box(x, 8, 2, 65, '#fff2b521');
    for (let y = 13; y < 73; y += 10) {
      box(x + 3, y, 3, 1, '#733e5738');
      box(x + 4, y - 1, 1, 3, '#733e5738');
    }
  }
  box(4, 77, 272, 69, '#874637');
  for (let row = 0; row < 9; row++) {
    const y = 77 + row * 8;
    for (let x = 4 - (row % 2) * 22; x < 276; x += 44) {
      const a = Math.max(4, x),
        len = min(x + 43, 276) - a;
      box(a, y, len, 7, pick(['#c47a4c', '#b96743', '#bc7045', '#d1854d']));
      box(a, y, len, 1, '#f2a160');
      box(a + 1, y + 4, 1, 1, bark);
      box(a + r(6) + 3, y + 3, r(9) + 4, 1, '#96453352');
    }
  }
  beam(4, 68, 272, 8);
  beam(3, 3, 274, 6);
  for (const x of [3, 89, 191, 270]) beam(x, 9, 6, 67);
  beam(3, 145, 274, 4);
  // View through the window matches weather and daylight outside.
  frame(105, 17, 76, 41, bark);
  box(108, 20, 70, 35, night ? '#35365e' : period.weather === 'storm' ? '#707da5' : '#8fdaec');
  disk(160, 31, 6, 6, cream);
  if (night) disk(158, 29, 5, 5, '#35365e');
  for (let x = 114; x < 177; x += 12)
    disk(
      x,
      49,
      7,
      6,
      night ? '#1b4052' : period.season === 'winter' ? '#f4fcff' : period.season === 'autumn' ? '#e38845' : '#5d9e56',
    );
  if (['snow', 'rain', 'storm'].includes(period.weather))
    for (let i = 0; i < 26; i++) {
      const t = period.weather === 'snow' ? 1 : 3;
      box(110 + ((i * 13) % 66), 21 + ((time * 9 * t + i * 17) % 30), 1, t, '#fffaf0a0');
    }
  box(141, 18, 4, 38, bark);
  box(106, 37, 73, 3, bark);
  for (const x of [102, 172]) {
    box(x, 16, 12, 38, deep);
    box(x + 2, 16, 7, 36, mid);
    box(x + 6, 16, 2, 36, pale);
    box(x - 1, 39, 14, 3, lite);
  }
  beam(100, 55, 85, 4);
  pot(115, 55, 0);
  // Lanterns, framed snapshots of friends and a collection shelf.
  for (let i = 0; i < 23; i++) {
    const y = 10 + sin(i * 0.29) * 6;
    if (i) line(12 + (i - 1) * 11, 10 + sin((i - 1) * 0.29) * 6, 12 + i * 11, y, ink);
    if (i % 2) {
      disk(12 + i * 11, y + 2, 4, 4, '#ffec8344');
      disk(12 + i * 11, y + 1, 1.4, 2, i % 3 ? cream : pale);
    }
  }
  const portraits = [host.resident.plot, ...(friends ?? []).map((f) => f.plot)].slice(0, 3);
  portraits.forEach((plot, i) => {
    const x = 45 + 24 * i - 12 * (portraits.length - 1);
    frame(x - 10, 23, 20, 22, bark);
    frame(x - 8, 25, 16, 18, pale, lite);
    portrait(plot, x, 40, 19);
  });
  beam(204, 46, 57, 3);
  if (style === 'library' || style === 'studio') books(207, 45, 12);
  else if (style === 'garden') for (const x of [215, 234, 251]) pot(x, 45, 1);
  else if (style === 'stars') {
    for (let i = 0; i < 12; i++) disk(207 + r(49), 24 + r(17), 1, 1, cream);
    disk(231, 32, 7, 7, deep);
    line(219, 36, 243, 28, lite, 2);
    disk(233, 28, 2, 1, pale);
  } else if (style === 'music') {
    for (let i = 0; i < 3; i++) {
      disk(214 + i * 17, 36, 7, 7, ink);
      disk(214 + i * 17, 36, 3, 3, i % 2 ? red : pale);
    }
  } else {
    for (let i = 0; i < 4; i++) {
      frame(208 + i * 13, 33, 8, 11, i % 2 ? cream : mid);
      box(207 + i * 13, 31, 10, 3, bark);
      box(209 + i * 13, 36, 6, 4, lite);
    }
  }
  // Hearth with hand-laid bricks.
  disk(232, 84, 34, 6, '#471d3655');
  frame(207, 55, 50, 29, bark);
  for (let row = 0; row < 5; row++)
    for (let i = 0; i < 5; i++) box(208 + 10 * i, 56 + 5 * row, 9, 4, pick(['#995046', '#c76d4f', '#b25c44']));
  frame(219, 64, 26, 20, ink);
  beam(203, 52, 58, 4);
  beam(212, 83, 40, 3);
  disk(232, 80, 25, 14, '#ffb53625');
  for (let i = 0; i < 17; i++) {
    const h = 3 + abs(sin(time * 3 + i * 0.6)) * 7 + 3 * sin(i * 0.2);
    box(224 + i, 82 - h, 1, h, '#ff7428');
    box(224 + i, 82 - h * 0.6, 1, h * 0.6, '#ffd04e');
  }
  for (const x of [219, 236]) box(x, 81, 10, 2, bark);
  pot(262, 95, 2);
  // Quilt, pillow and bedside lamp.
  disk(53, 116, 40, 5, '#57284460');
  for (const x of [17, 81]) beam(x, 65, 5, 52);
  frame(22, 72, 59, 40, bark);
  frame(24, 76, 55, 32, cream);
  frame(34, 78, 34, 12, '#fffbe0', '#e1aa77');
  if (sleeping) {
    portrait(sleeping.resident.plot, 51, 98 + sin(time * 2) * 0.65, 44, false, true);
    for (let i = 0; i < 2; i++) {
      const d = (time * 5 + i * 11) % 22;
      const u = 62 + d * 0.5,
        v = 67 - d;
      box(u, v, 4, 1, cream);
      line(u + 3, v, u, v + 3, cream);
      box(u, v + 3, 4, 1, cream);
    }
  }
  frame(23, 93, 57, 17, mid);
  for (let i = 0; i < 7; i++) for (let j = 0; j < 2; j++) if ((i + j) % 2 === 0) box(24 + i * 8, 94 + j * 7, 8, 7, deep);
  box(23, 92, 57, 3, pale);
  beam(18, 110, 68, 4);
  frame(89, 82, 19, 18, wood);
  beam(87, 81, 23, 3);
  disk(98, 91, 2, 2, lite);
  box(97, 67, 3, 14, bark);
  disk(98, 66, 15, 15, '#ffd06342');
  for (let j = 0; j < 9; j++) box(93 - j * 0.45, 62 + j, 11 + j * 0.9, 1, j === 8 ? bark : cream);
  // Woven rug and a tea service.
  for (const [radius, c] of [
    [64, ink],
    [62, deep],
    [58, pale],
    [56, mid],
    [52, deep],
  ] as const)
    disk(156, 114, radius, radius * 0.39, c);
  for (let i = 0; i < 26; i++) disk(156 + cos((i * Math.PI) / 13) * 55, 114 + sin((i * Math.PI) / 13) * 21, 1, 1, pale);
  for (const [i, p] of occupants.entries()) {
    if (p === sleeping) continue;
    const together = occupants.length > 1;
    const x = together ? (i === 0 ? 123 : 189) : 152;
    disk(x, 116, 12, 3, '#25193355');
    portrait(p.resident.plot, x, 116 + sin(time * 2 + i) * 0.8, 51, i === 1);
    if (!together) {
      for (const dir of [-1, 1]) {
        line(x, 112, x + dir * 10, 108, deep, 4);
        line(x, 111, x + dir * 10, 107, cream, 2);
      }
    }
  }
  const tableX = occupants.length === 1 && !sleeping ? 194 : 156;
  for (const dx of [-12, 10]) beam(tableX + dx, 119, 3, 9);
  disk(tableX, 119, 18, 6, bark);
  disk(tableX, 116, 18, 6, '#edaa63');
  for (const d of [-9, 9]) {
    const sip = occupants.length > 1 ? Math.max(0, sin(time * 1.6 + (d < 0 ? 0 : Math.PI))) ** 4 : 0;
    const cup = tableX + d * (1 + sip * 1.4),
      level = 111 - sip * 8;
    box(cup - 3, level, 6, 6, cream);
    box(cup - 2, level, 4, 2, bark);
    if (occupants.length > 1)
      for (let j = 0; j < 3; j++) {
        const v = (j * 4 + time * 5) % 12;
        box(cup + sin(v * 0.6), level - 2 - v, 2, 2, '#fff3ddaa');
      }
  }
  disk(tableX, 115, 5, 3, cream);
  disk(tableX, 114, 3, 2, red);
  if (occupants.length > 1) {
    const x = 156,
      y = 83 + sin(time * 2) * 2;
    disk(x, y, 7, 6, cream);
    for (const d of [-2, 2]) disk(x + d, y - 1, 1.7, 1.5, red);
    for (let i = 0; i < 4; i++) box(x - 3 + i, y + i, 7 - 2 * i, 1, red);
  }
  // Favorite pastime on the workbench.
  frame(219, 112, 45, 22, bark);
  beam(217, 110, 49, 4);
  for (const x of [221, 243]) {
    frame(x, 116, 18, 15, wood);
    box(x + 7, 120, 4, 2, lite);
  }
  if (style === 'music') {
    frame(220, 97, 41, 14, deep);
    for (let j = 0; j < 10; j++) {
      box(221 + j * 4, 102, 3, 8, cream);
      if (j % 3) box(220 + j * 4, 102, 2, 4, ink);
    }
  } else if (style === 'stars') {
    for (const s of [-1, 1]) line(238, 98, 238 + s * 9, 109, bark, 2);
    line(226, 100, 250, 89, deep, 6);
    line(244, 89, 248, 97, lite, 3);
  } else if (style === 'studio') {
    frame(228, 87, 24, 21, cream);
    disk(245, 93, 3, 3, lite);
    for (let i = 0; i < 21; i++) box(230 + i, 102 + sin(i * 0.4) * 2, 1, 4, mid);
    box(225, 108, 31, 2, wood);
  } else if (style === 'garden') {
    pot(230, 110, 1);
    pot(252, 110, 2);
  } else if (style === 'kitchen') {
    disk(236, 105, 9, 5, lite);
    for (let i = 0; i < 3; i++) line(229 + i * 5, 102, 232 + i * 5, 106, bark);
  } else books(222, 110, 10);
  pot(16, 137, 2);
  pot(267, 139, 1);
  if (night) box(0, 2, 280, 149, '#351c561f');
  g.restore();
  return (screenX: number, screenY: number) => {
    const x = (screenX * ratio - left) / scale,
      y = (screenY * ratio - top) / scale;
    return faces.find((f) => abs(x - f.x) < f.half && abs(y - f.y) < f.half)?.plot;
  };
}
