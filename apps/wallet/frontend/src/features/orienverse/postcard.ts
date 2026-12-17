import type { scene } from './scene.ts';
import { dice } from './world.ts';

export type Snapshot = ReturnType<ReturnType<typeof scene>['snapshot']>;
export type Frame = 'airmail' | 'starlight';

// A tiny hand-lettered wordmark keeps its shape on every desktop.
const type: Record<string, number[]> = {
  O: [14, 17, 17, 17, 17, 17, 14],
  R: [30, 17, 17, 30, 20, 18, 17],
  I: [31, 4, 4, 4, 4, 4, 31],
  E: [31, 16, 16, 30, 16, 16, 31],
  N: [17, 25, 25, 21, 19, 19, 17],
  V: [17, 17, 17, 17, 17, 10, 4],
  S: [15, 16, 16, 14, 1, 1, 30],
};

export function postcard(shot: Snapshot, style: Frame, line: string) {
  const { image, date, portrait } = shot;
  const night = style === 'starlight';
  const paper = night ? '#252042' : '#fff3d7';
  const ink = night ? '#ffe7a6' : '#35304b';
  const accent = night ? '#af94ed' : '#cf5262';
  const print = night ? '#ccc5fd' : '#47636d';
  const canvas = document.createElement('canvas');
  // Keep every pixel of the view. The two export formats share this master.
  const h = Math.round((448 * image.height) / image.width);
  const foot = 16 + h;
  const height = foot + 64;
  const scale = 1920 / Math.max(480, height);
  canvas.width = Math.round(480 * scale);
  canvas.height = Math.round(height * scale);
  const g = canvas.getContext('2d')!;
  g.imageSmoothingEnabled = false;
  g.scale(scale, scale);
  function box(x: number, y: number, w: number, h: number, color: string) {
    g.fillStyle = color;
    g.fillRect(x, y, w, h);
  }
  function spark(x: number, y: number, c: string, s = 1) {
    box(x - s, y - 3 * s, 2 * s, 6 * s, c);
    box(x - 3 * s, y - s, 6 * s, 2 * s, c);
    box(x - 1.5 * s, y - 1.5 * s, 3 * s, 3 * s, c);
  }
  box(0, 0, 481, height + 1, paper);
  if (night) {
    const { r } = dice(7825);
    for (let i = 0; i < 1350; i++) box(r(480), r(height), 0.6, 0.6, i % 4 ? '#fbdf995c' : '#ad88ff94');
    for (let i = 0; i < 2; i++) {
      g.strokeStyle = i ? '#9672b7' : '#ffde89';
      g.lineWidth = 0.75;
      g.strokeRect(4.5 + i * 2, 4.5 + i * 2, 471 - i * 4, height - 9 - i * 4);
    }
    for (let x = 20; x < 480; x += 22) {
      spark(x, 6, x % 4 ? accent : ink, 0.65);
      spark(x, height - 6, ink, 0.45);
    }
    for (let y = 20; y < height - 10; y += 24) for (const x of [6, 474]) spark(x, y, ink, 0.5);
  } else {
    g.save();
    g.beginPath();
    g.rect(3, 3, 474, height - 6);
    g.clip();
    g.transform(1, 0, -0.48, 1, 0, 0);
    for (let x = 0; x < 480 + height * 0.48; x += 24) {
      box(x, 0, 7, height, '#e17064');
      box(x + 12, 0, 7, height, '#459498');
    }
    g.restore();
    box(8, 8, 464, height - 16, paper);
  }
  box(14, 14, 452, h + 4, night ? '#9a7bc8' : '#ebc89e');
  box(15, 15, 450, h + 2, night ? '#ffdd8b' : '#775054');
  g.drawImage(image, 16, 16, 448, h);
  // Folded corners and a pair of glints.
  for (const side of [0, 480]) {
    g.save();
    g.translate(side, 0);
    if (side) g.scale(-1, 1);
    for (let i = 0; i < 12; i++) box(13, 13 + i, 12 - i, 1, night ? '#9070be' : '#f8bf72');
    spark(15, 15, '#fff4be', 1.3);
    spark(23, 11, ink, 0.5);
    g.restore();
  }
  // Pixel heart, double-struck lettering and a local season/event imprint.
  const heart = ['01100110', '11111111', '11111111', '11111111', '01111110', '00111100', '00011000'];
  heart.forEach((row, y) =>
    [...row].forEach((dot, x) => {
      if (dot === '1') box(22 + x * 3, foot + 19 + y * 3, 3, 3, y > 4 ? '#ce4461' : '#ff7280');
    }),
  );
  box(26, foot + 23, 5, 3, '#ffebbc');
  spark(46, foot + 16, night ? ink : '#f19a42', 0.8);
  for (const offset of [1, 0])
    [...'ORIENVERSE'].forEach((letter, i) => {
      type[letter]!.forEach((row, y) => {
        for (let x = 0; x < 5; x++)
          if (row & (16 >> x)) box(56 + i * 14 + x * 2 + offset, foot + 12 + y * 2 + offset, 2, 2, offset ? accent : ink);
      });
    });
  g.fillStyle = print;
  g.font = '600 10px system-ui, sans-serif';
  g.fillText(line, 56, foot + 43, 249);
  // A perforated stamp with the followed Orien or a little hillside cottage.
  g.save();
  g.translate(426, foot + 13);
  g.rotate(0.085);
  for (const d of [-1, 1])
    for (let j = -24; j <= 24; j += 6) {
      box(j - 2, d * 28 - 2, 4, 4, '#fffdf1');
      box(d * 28 - 2, j - 2, 4, 4, '#fffdf1');
    }
  box(-28, -28, 56, 56, '#fffdf1');
  box(-25, -25, 50, 50, '#473754');
  box(-24, -24, 48, 48, night ? '#514485' : '#78c4c7');
  for (const [x, y] of [
    [-17, -13],
    [15, 11],
    [13, -16],
    [-14, 16],
  ] as const)
    spark(x, y, '#fff2a9', 0.8);
  if (portrait) {
    g.drawImage(portrait.image, -23, -(35 - portrait.height / 2) * 1.15, 46, 46);
  } else {
    box(7, -18, 10, 10, '#ffe59a');
    if (night) box(5, -19, 9, 9, '#514485');
    for (let x = -24; x < 24; x++) {
      const y = Math.round(9 + 3 * Math.sin(x / 7));
      box(x, y, 1, 24 - y, night ? '#8067ae' : '#699b62');
    }
    box(-12, -1, 23, 16, '#743b4b');
    box(-10, 0, 19, 13, '#ffcf83');
    box(-4, 5, 6, 9, '#903e47');
    box(4, 4, 3, 4, '#fff9cc');
    box(-11, -11, 4, 10, '#743b4b');
    for (let i = 0; i < 8; i++) box(-2 - i * 2, -14 + i * 2, 4 + i * 4, 2, i === 7 ? '#733349' : '#e65a55');
  }
  g.restore();
  // Ink cancellation, only the date, never an account or a location.
  g.save();
  g.translate(352, foot + 23);
  g.rotate(-0.12);
  g.strokeStyle = g.fillStyle = print;
  g.lineWidth = 1;
  for (const r of [23, 20]) {
    g.beginPath();
    g.arc(0, 0, r, 0, Math.PI * 2);
    g.stroke();
  }
  g.textAlign = 'center';
  g.font = 'bold 8px monospace';
  const pad = (n: number) => String(n).padStart(2, '0');
  g.fillText(pad(date.getMonth() + 1) + ' / ' + pad(date.getDate()), 0, 1);
  g.font = 'bold 6px monospace';
  g.fillText(String(date.getFullYear()), 0, 12);
  box(-13, 4, 26, 0.8, print);
  spark(0, -10, print, 0.9);
  for (const y of [-6, 0, 6]) {
    g.beginPath();
    for (let x = 26; x < 63; x++) g.lineTo(x, y + 1.6 * Math.sin(x * 0.29));
    g.stroke();
  }
  g.restore();
  return canvas;
}
