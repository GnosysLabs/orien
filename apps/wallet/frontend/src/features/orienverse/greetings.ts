import { ink, layer, type paint } from './paint.ts';
import type { Walker } from './world.ts';
import type { Coat } from './sprites.ts';

// Draw a small sticker on its own pixel grid. The white keyline keeps it
// legible against both rooftops and trees. The pivot sits at the palm.
function hand() {
  const pixels = [
    '.........hh.......',
    '.....hh.hyyg......',
    '....hyyghyyg.hh...',
    '....hyyghyyghyyg..',
    '....hyyghyyghyyg..',
    '....hyyghyyghyyg.h',
    '....hyyghyyghyyghy',
    '....hyyghyyghyyghy',
    '.hh.hyyghyyghyyghy',
    'hyyghyyyyyyyyyyghy',
    '.hyyhyyyyyyyyyyyyg',
    '.hyyyyyyyyyyyyyyyg',
    '..hyyghhhyyyyyyyyg',
    '...hyyygggyyyyyygg',
    '...hyyyyyyyyyyyygg',
    '....hyyyyyyyyyygg.',
    '.....hyyyyyyyygg..',
    '......ggggggggg...',
  ];
  const g = layer(22, 22);
  for (const radius of [2, 1, 0]) {
    for (const [j, row] of pixels.entries())
      for (let i = 0; i < row.length; i++) {
        const tile = row[i];
        if (tile === '.') continue;
        g.fillStyle =
          radius === 2
            ? '#fffbed'
            : radius === 1
              ? ink
              : tile === 'h'
                ? '#fff6ae'
                : tile === 'g'
                  ? '#ee9028'
                  : '#ffcf3d';
        g.fillRect(i + 2 - radius, j + 2 - radius, 2 * radius + 1, 2 * radius + 1);
      }
  }
  // Leave ink between the four fingers.
  g.fillStyle = '#8d4b2b';
  for (const [x, y, h] of [
    [7, 3, 6],
    [11, 4, 5],
    [15, 7, 3],
  ] as const)
    g.fillRect(2 + x, 2 + y, 1, h);
  return g.canvas;
}

export function greetings(g: CanvasRenderingContext2D, pen: ReturnType<typeof paint>, coats: Map<number, Coat>) {
  const sticker = hand();
  const { pixel, line } = pen;
  const started = new Map<number, number>();
  const sideByPlot = new Map<number, number>();
  const duration = 1.35;
  const waving = new Set<number>();
  return (people: Walker[], time: number) => {
    waving.clear();
    // Trigger once on approach. The greeting gets two full swings, even
    // when the pair is only close for a fraction of a second.
    for (const p of people) {
      const { plot, friends } = p.resident;
      if (!p.walking || p.door || !friends?.length || time - (started.get(plot) ?? -Infinity) < 7) continue;
      const friend = people.find(
        (q) =>
          !q.indoors &&
          !q.door &&
          friends.some((f) => f.plot === q.resident.plot) &&
          Math.hypot(p.pos.x - q.pos.x, p.pos.y - q.pos.y) < 38,
      );
      if (!friend) continue;
      const other = friend.resident.plot;
      // One at a time, so two icons never merge as friends cross.
      if (time - (started.get(other) ?? -Infinity) < duration) continue;
      sideByPlot.delete(plot);
      started.set(plot, time);
      if (friend.walking && time - (started.get(other) ?? -Infinity) >= 7) {
        sideByPlot.delete(other);
        started.set(other, time + duration);
      }
    }
    for (const p of people) {
      const plot = p.resident.plot,
        start = started.get(plot);
      if (start === undefined || p.indoors || p.door) continue;
      const t = (time - start) / duration;
      const coat = coats.get(plot);
      if (t < 0 || t >= 1 || !coat?.frame) continue;
      waving.add(plot);
      const swing = Math.sin(t * Math.PI * 4);
      const rise = Math.min(1, t * 8, (1 - t) * 8);
      const y = p.pos.y - coat.height - 9 - 2 * rise;
      // Pick the clearest spot once per greeting. Changing sides on each
      // frame would make the sticker jump when the two walkers pass.
      if (!sideByPlot.has(plot)) {
        const room = (dx: number) => {
          let space = 1;
          for (const q of people) {
            if (p === q || q.indoors) continue;
            const height = coats.get(q.resident.plot)?.height ?? 22;
            space = Math.min(
              space,
              Math.max(
                Math.abs(p.pos.x + dx - q.pos.x) / 28,
                Math.abs(y - 5 - (q.pos.y - height / 2)) / (height / 2 + 12),
              ),
            );
          }
          return space;
        };
        const choices = [0, 28, -28];
        sideByPlot.set(
          plot,
          choices.reduce((best, dx) => (room(dx) > room(best) ? dx : best)),
        );
      }
      const cx = p.pos.x + sideByPlot.get(plot)!;
      g.save();
      g.globalAlpha = rise;
      g.save();
      g.translate(pixel(cx), pixel(y));
      g.rotate(-0.2 + 0.38 * swing);
      const size = pixel(20);
      g.drawImage(sticker, -Math.round(size * 0.53), -Math.round(size * 0.72), size, size);
      g.restore();
      for (const side of [-1, 1]) {
        const x = cx + side * (15 + Math.abs(swing) * 2) + swing * 2 - 2,
          v = y - 6;
        for (const width of [3, 1.5]) {
          const color = width === 3 ? ink : '#fff8cf';
          line(x - side * 2 - width / 2, v - 4 - width / 2, x - width / 2, v - 2 - width / 2, color, width);
          line(x - width / 2, v - 2 - width / 2, x + side - width / 2, v + 1 - width / 2, color, width);
        }
      }
      g.restore();
    }
    return waving;
  };
}
