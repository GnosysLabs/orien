import { drawOrien, looks } from '../pets/orien.ts';
import { type paint, layer, ink, bark, cream, lite, red, leaf } from './paint.ts';
import type { Resident, Walker } from './world.ts';
const { min, max, round: rnd, sin, cos, floor, PI, abs } = Math;
type Frame = { small: HTMLCanvasElement; close: HTMLCanvasElement };
export type Coat = Resident & { height: number; frame?: Frame; blink?: Frame };
// Both pixel grids come from the same outfit SVG, aligned at the feet.
// Keep the original bold outlines for small sprites and finer features for close-ups.
const source = 320;
function raster(raw: Uint8ClampedArray, tile: 80 | 160) {
  const step = source / tile;
  const samples = step * step;
  const shadeStep = tile === 80 ? 17 : 8;
  const out = layer(tile, tile);
  const pixels = out.createImageData(tile, tile),
    rgba = pixels.data;
  let top = (tile * 7) / 8;
  for (let y = 0; y < tile; y++)
    for (let x = 0; x < tile; x++) {
      let red = 0,
        green = 0,
        blue = 0,
        a = 0,
        shadows = 0;
      for (let j = 0; j < step; j++)
        for (let i = 0; i < step; i++) {
          let k = ((y * step + j) * source + x * step + i) * 4,
            w = raw[k + 3]!;
          red += w * raw[k]!;
          green += w * raw[k + 1]!;
          blue += w * raw[k + 2]!;
          a += w;
          if (raw[k]! < 50 && raw[k + 1]! < 45 && raw[k + 2]! < 63) shadows += w;
        }
      if (a < 57.5 * samples) continue;
      top = min(top, y);
      let k = (x + y * tile) * 4,
        channels: [number, number, number] = [red / a, green / a, blue / a];
      // Keep small pupils and thin mouths legible even on the lightest coats.
      if (shadows > a * 0.41) channels = [32, 22, 46];
      let value = 0.3 * channels[0] + 0.5 * channels[1] + 0.2 * channels[2];
      for (let j = 0; j < 3; j++) rgba[k + j] = rnd((channels[j]! * 1.1 - value * 0.1) / shadeStep) * shadeStep;
      rgba[k + 3] = a < 119 * samples ? 206 : 255;
    }
  for (let k = 0; k < rgba.length; k += 4) {
    if (rgba[k + 3]) continue;
    const a = k + 3,
      stride = tile * 4;
    if (rgba[a - 4]! >= 205 || rgba[a + 4]! >= 205 || rgba[a - stride]! >= 205 || rgba[a + stride]! >= 205) {
      rgba[k] = 54;
      rgba[k + 1] = 35;
      rgba[k + 2] = 62;
      rgba[k + 3] = 204;
    }
  }
  out.putImageData(pixels, 0, 0);
  return { image: out.canvas, top };
}
function makePixels(svg: string, done: (frame: Frame, height: number) => void) {
  const img = new Image();
  img.onload = () => {
    const src = layer(source, source);
    src.drawImage(img, 0, 0);
    const raw = src.getImageData(0, 0, source, source).data;
    const small = raster(raw, 80);
    const close = raster(raw, 160);
    done({ small: small.image, close: close.image }, Math.ceil((70 - small.top) / 2));
  };
  img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
}
export function prepare(resident: Resident, ready: () => void) {
  const c: Coat = { ...resident, height: 27 };
  const svg = drawOrien(c.seed, { stage: c.stage, outfit: { ...c.outfit, aura: null }, still: true })
    .replace('<svg ', `<svg xmlns="http://www.w3.org/2000/svg" width="${source}" height="${source}" `)
    .replace('viewBox="0 0 200 210"', 'viewBox="-28 -28 256 256"')
    .replace(/<ellipse class="glow".*?<g class="bod">/, '<g class="bod">');
  const eyeHeight = { bun: 134, bean: 118, drop: 120, orb: 122, cloud: 124, star: 120 }[looks(c.seed).shape];
  const blink = svg.replace(
    '<g class="eyes">',
    '<g class="eyes" transform="translate(0 ' + eyeHeight + ') scale(1 .14) translate(0 -' + eyeHeight + ')">',
  );
  makePixels(svg, (image, height) => {
    c.frame = image;
    c.height = height;
    ready();
    makePixels(blink, (image) => {
      c.blink = image;
    });
  });
  return c;
}
export function spritePainter(g: CanvasRenderingContext2D, coats: Map<number, Coat>, pen: ReturnType<typeof paint>) {
  const { box, line, disk, pixel } = pen;
  function effect(c: Coat, x: number, y: number, front: boolean, time: number) {
    let id = c.outfit?.aura;
    if (!id) return;
    let factor = c.stage === 'Visitor' ? 0.64 : c.stage === 'Local' ? 0.82 : 1;
    y -= factor * 10;
    if (id === 'aura-notes' || id === 'aura-sparkles') {
      if (!front) return;
      for (let j = 0; j < (id === 'aura-notes' ? 4 : 6); j++) {
        let k = time * 3 + j * 2 + c.seed;
        let u = x + [-14, 12, 14, -13, -6, 7][j]! * factor,
          v = y + [-3, -8, 4, 6, -14, -14][j]! * factor + sin(k) * 1.3;
        if (id === 'aura-sparkles') {
          box(u, v, 1, 1, cream);
          if (sin(k) > 0.05) {
            box(u - 1, v, 3, 1, cream);
            box(u, v - 1, 1, 3, cream);
            box(u, v, 1, 1, '#fff');
          }
        } else {
          let tone = ['#fff3c4', '#ffb3e1', '#8ff0ff', '#d3c4ff'][j]!;
          box(u - 1, v, 2, 2, ink);
          box(u, v - 3, 1, 4, tone);
          box(u + 1, v - 3, 2, 1, tone);
          box(u - 1, v, 2, 1, tone);
        }
      }
      return;
    }
    if (id !== 'aura-hearts' && id !== 'aura-moon' && id !== 'aura-blocks') return;
    let [count, period, rx, ry]: [number, number, number, number] =
      id === 'aura-hearts' ? [3, 7, 14, 3.5] : id === 'aura-moon' ? [1, 11, 15, 4] : [4, 9, 14.5, 3];
    for (let i = 0; i < count; i++) {
      let a = (time / period + i / count) * 2 * PI;
      if (sin(a) >= 0 !== front) continue;
      let u = x + cos(a) * rx * factor,
        v = y + (sin(a) * ry - (id === 'aura-moon' ? 4 : 0)) * factor;
      if (id === 'aura-hearts') {
        let tone = ['#ff77a3', '#ff9ec4', '#ff5f95'][i]!;
        box(u - 1, v - 1, 1, 1, tone);
        box(u + 1, v - 1, 1, 1, tone);
        box(u - 1, v, 3, 1, tone);
        box(u, v + 1, 1, 1, red);
      } else if (id === 'aura-moon') {
        disk(u, v, 2, 2, '#ffffce');
        box(u - 1, v - 1, 1, 1, '#ccc8b8');
        box(u, v + 1, 2, 1, '#ccc8b8');
      } else {
        box(u - 1, v - 1, 3, 3, ['#ffb345', '#ff85af', '#ad82fa', '#64e1e5'][i]!);
        box(u - 1, v - 1, 3, 1, cream);
      }
    }
  }
  return (p: Walker, time: number) => {
    const c = coats.get(p.resident.plot)!;
    let walk = (p.walking || p.plan?.kind === 'chase') && !p.friend,
      hop = walk ? rnd(2 * abs(sin(time * 8 + p.resident.plot))) : sin(time * 2 + p.resident.plot) > 0.8 ? 1 : 0;
    let x = p.pos.x,
      y = p.pos.y - hop,
      s = p.flip ? -1 : 1;
    let frame = ((time + p.resident.plot * 3) % 5 < 0.15 && c.blink) || c.frame;
    if (!frame) return;
    disk(x, p.pos.y, c.stage === 'Visitor' ? 6 : 9, 2, '#42283e63');
    effect(c, x, y, false, time);
    g.save();
    g.translate(pixel(x), pixel(y));
    g.scale(s, 1);
    g.drawImage(pen.scale >= 3.5 ? frame.close : frame.small, -pixel(20), -pixel(35), pixel(40), pixel(40));
    g.restore();
    effect(c, x, y, true, time);
    function rect(a: number, b: number, u: number, v: number, c: string) {
      box(x + (s === 1 ? a : -a - u + 1), y + b, u, v, c);
    }
    if (p.friend && p.friend.resident.plot > p.resident.plot) {
      let u = rnd((p.pos.x + p.friend.pos.x) / 2),
        v = min(y, p.friend.pos.y) - max(c.height, coats.get(p.friend.resident.plot)!.height || 26) - 7 + rnd(sin(time * 4));
      if (p.plan?.kind === 'gift') {
        const a = u + 6 * sin(time * 1.8),
          b = y - 6 - abs(cos(time * 1.8)) * 5;
        box(a - 4, b - 3, 9, 7, red);
        box(a - 5, b - 4, 11, 2, '#ff8070');
        box(a - 1, b - 4, 2, 8, lite);
        for (const side of [-1, 1]) disk(a + side * 2, b - 5, 1.4, 1.3, cream);
      }
      disk(u, v, 5, 4, (p.plan?.bond ?? 0) >= 3 ? '#ffcc82' : '#fff9dc');
      box(u - 2, v - 2, 2, 2, red);
      box(u + 1, v - 2, 2, 2, red);
      box(u - 2, v - 1, 5, 1, red);
      box(u - 1, v, 3, 1, red);
      box(u, v + 1, 1, 1, red);
    }
    if (!walk && p.n.tag === 'fish') {
      line(x + 4, y - 4, x + 14, y - 15, bark);
      line(x + 14, y - 15, x + 20, y + 3, '#fdf3c1');
      box(x + 19, y + 3, 3, 2, red);
    } else if (!walk && !p.friend && p.n.tag === 'music') {
      rect(12, -23, 1, 5, ink);
      rect(13, -23, 3, 2, ink);
      rect(10, -19, 3, 2, ink);
    } else if (!walk && !p.friend && p.n.tag === 'market') {
      disk(x + 5, y - 4, 2, 2, red);
      box(x + 4, y - 7, 2, 1, leaf);
    } else if (!walk && !p.friend && p.n.tag === 'garden') {
      rect(5, -5, 5, 4, '#437498');
      rect(9, -5, 3, 1, '#5896a5');
      rect(12, -4 + (floor(time * 5) % 4), 1, 2, '#97f6fc');
    }
  };
}
