import { type paint, bark, wood, ink, cream, red, lite } from './paint.ts';
import { sites, type Projects } from './world.ts';

const { sin, cos, PI } = Math;
export function landmark(pen: ReturnType<typeof paint>, item: Projects['items'][number], time: number) {
  const { box, line, disk } = pen;
  const { x, y } = sites[item.kind];
  const blue = '#386293',
    sky = '#72dbf4',
    gold = '#ffb633',
    white = '#fffbe5';
  disk(x, y, 32, 10, '#39365344');
  disk(x, y - 2, 31, 9, '#e5ab6a');
  disk(x, y - 3, 30, 8, '#f8d799');
  for (let i = 0; i < 24; i++) {
    const u = x + Math.cos(i * 7) * 27,
      v = y - 2 + Math.sin(i * 7) * 7;
    box(u, v, 2, 1, i % 2 ? '#efb873' : white);
  }
  if (item.finished == null) {
    const h = 9 + Math.floor((22 * item.progress) / item.goal);
    for (const s of [-1, 1]) {
      box(x + 21 * s - 1, y - h, 3, h, bark);
      box(x + 21 * s, y - h, 1, h, lite);
      line(x + 21 * s, y - h + 3, x - 21 * s, y - 3, wood, 2);
    }
    for (let i = 0; i < h; i += 9) box(x - 24, y - i - 4, 49, 3, wood);
    box(x - 14, y - 20, 29, 16, ink);
    box(x - 13, y - 19, 27, 14, blue);
    line(x - 8, y - 13, x, y - 17, white);
    line(x, y - 17, x + 8, y - 13, white);
    box(x - 6, y - 13, 13, 5, cream);
    box(x - 1, y - 12, 3, 4, blue);
    box(x - 15, y + 1, 31, 4, bark);
    if (item.progress) box(x - 14, y + 2, (29 * item.progress) / item.goal, 2, gold);
    return;
  }
  if (item.kind === 'fountain') {
    for (const [dy, r] of [
      [-3, 26],
      [-18, 13],
    ] as const) {
      disk(x, y + dy, r, 8, blue);
      disk(x, y + dy - 3, r, 7, white);
      disk(x, y + dy - 3, r - 2, 5, '#3caddd');
      disk(x, y + dy - 4, r - 6, 3, sky);
      box(x - 3, y + dy - 16, 7, 13, '#83a5be');
      box(x - 2, y + dy - 16, 3, 13, white);
      for (const s of [-1, 1])
        for (let j = 0; j < 9; j++) {
          const t = (time * 1.2 + j / 9) % 1;
          box(x + s * (2 + t * r * 0.7), y + dy - 17 + 14 * t * t - 6 * sin(PI * t), 1.6, 2, j % 3 ? sky : white);
        }
    }
    disk(x, y - 36, 4, 4, gold);
    disk(x - 1, y - 38, 2, 1, cream);
  } else if (item.kind === 'playground') {
    for (const s of [-1, 1]) {
      const u = x + s * 22;
      for (const side of [-1, 1]) {
        line(u, y - 33, u + side * 8, y, bark, 4);
        line(u - 1, y - 33, u + side * 8 - 1, y - 2, '#ef6545', 2);
        box(u + side * 8 - 3, y - 3, 6, 3, blue);
      }
      const dx = sin(time * 2 + s) * 3;
      for (const side of [-1, 1]) line(x + s * 11 + side * 5, y - 32, x + s * 11 + side * 5 + dx, y - 9, bark);
      box(x + s * 11 - 7 + dx, y - 10, 15, 4, blue);
      box(x + s * 11 - 7 + dx, y - 10, 15, 2, sky);
    }
    box(x - 26, y - 34, 53, 5, bark);
    box(x - 26, y - 34, 53, 3, gold);
    box(x - 26, y - 34, 53, 1, cream);
    for (const s of [-1, 1]) {
      box(x + 22 * s, y - 45, 1, 13, bark);
      for (let i = 0; i < 7; i++) box(x + 22 * s + i, y - 45 + Math.floor(i / 2), 1, 7 - i, s > 0 ? red : blue);
      box(x + 22 * s - 1, y - 33, 2, 2, ink);
    }
  } else if (item.kind === 'observatory') {
    disk(x, y - 21, 22, 21, ink);
    disk(x, y - 21, 21, 20, blue);
    disk(x - 5, y - 25, 14, 14, '#697fd2');
    box(x - 21, y - 21, 43, 21, cream);
    box(x - 24, y - 23, 49, 4, bark);
    box(x - 6, y - 13, 13, 13, bark);
    for (const u of [-14, 14]) {
      box(x + u - 3, y - 16, 7, 9, ink);
      box(x + u - 2, y - 15, 5, 7, lite);
    }
    const v = y - 44 + sin(time * 0.45) * 5;
    line(x, y - 29, x + 23, v, ink, 10);
    line(x, y - 31, x + 23, v - 2, '#9372b2', 5);
    line(x + 19, v - 5, x + 25, v + 5, gold, 4);
    disk(x + 24, v, 3, 5, sky);
  } else if (item.kind === 'lighthouse') {
    for (let j = 0; j < 48; j++) {
      const w = 14 - Math.floor(j / 8);
      box(x - w, y - j, 2 * w + 1, 1, Math.floor(j / 11) % 2 ? red : white);
      box(x + w - 4, y - j, 5, 1, '#532c5455');
    }
    box(x - 4, y - 12, 9, 13, bark);
    box(x - 12, y - 47, 25, 4, ink);
    box(x - 8, y - 59, 17, 12, blue);
    box(x - 6, y - 58, 13, 10, gold);
    for (let j = 0; j < 9; j++) box(x - 10 + j, y - 60 - j, 21 - 2 * j, 1, red);
    const beam = cos(time * 1.5);
    for (let i = 1; i < 56; i++) box(x + beam * i, y - 53 - i * 0.12, 2, 2 + i * 0.24, '#fff8a836');
    disk(x + 4 * beam, y - 53, 3, 4, white);
  } else {
    for (const s of [-1, 1]) {
      line(x, y - 31, x + 16 * s, y, ink, 5);
      line(x, y - 31, x + 16 * s, y, blue, 3);
      box(x + 16 * s - 4, y - 3, 9, 4, bark);
      box(x + 16 * s - 4, y - 3, 9, 2, gold);
    }
    const wheel = (j: number) => ({
      u: x + 25 * cos((j * PI) / 5 + time * 0.23),
      v: y - 32 + 25 * sin((j * PI) / 5 + time * 0.23),
    });
    for (let j = 0; j < 10; j++) {
      const { u, v } = wheel(j),
        b = wheel(j + 1);
      line(x, y - 32, u, v, cream, 1.5);
      line(u, v, b.u, b.v, red, 3);
      line(u, v, b.u, b.v, gold, 1);
      disk((u + b.u) / 2, (v + b.v) / 2, 1, 1, Math.sin(j + time * 3) > 0 ? white : gold);
    }
    for (let j = 0; j < 10; j++) {
      const { u, v } = wheel(j);
      box(u - 5, v - 1, 11, 8, ink);
      box(u - 4, v, 9, 3, white);
      const color = [red, blue, gold, '#b25299', '#399477'][j % 5]!;
      box(u - 4, v + 3, 9, 3, color);
      box(u - 3, v + 5, 7, 1, '#4c263c66');
      box(u - 5, v - 2, 11, 2, color);
      box(u - 4, v - 3, 9, 1, cream);
      box(u, v, 1, 3, bark);
      box(u + 2, v, 2, 2, '#addfed');
    }
    disk(x, y - 32, 5, 5, red);
    disk(x, y - 32, 3, 3, cream);
  }
}
