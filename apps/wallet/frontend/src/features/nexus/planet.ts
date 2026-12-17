import { getPosition } from 'suncalc';
import countries from '../../../../../../web/public/netviz/countries-110m.json';

export type Quake = { lat: number; lon: number; mag: number; place: string; time: number };
const rad = Math.PI / 180;
let texture: Uint8ClampedArray | undefined;

// Rasterize the same Natural Earth outlines as ORIEN's network map once.
function land() {
  if (texture) return texture;
  const canvas = document.createElement('canvas');
  canvas.width = 1024;
  canvas.height = 512;
  const ctx = canvas.getContext('2d')!;
  const { scale, translate } = countries.transform;
  const paths = countries.arcs.map((arc) => {
    let x = 0,
      y = 0;
    return arc.map(
      ([dx, dy]) =>
        [
          (((x += dx!) * scale[0]! + translate[0]! + 180) * 1024) / 360,
          ((90 - ((y += dy!) * scale[1]! + translate[1]!)) * 512) / 180,
        ] as const
    );
  });
  for (const shape of countries.objects.countries.geometries) {
    const polygons = (shape.type === 'Polygon' ? [shape.arcs] : shape.arcs) as number[][][];
    for (const polygon of polygons) {
      ctx.beginPath();
      for (const ring of polygon) {
        let start = true;
        for (const id of ring) {
          const line = id < 0 ? paths[~id]!.slice().reverse() : paths[id]!;
          for (const [x, y] of line) {
            if (start) ctx.moveTo(x, y);
            else ctx.lineTo(x, y);
            start = false;
          }
        }
        ctx.closePath();
      }
      ctx.fill('evenodd');
    }
  }
  return (texture = ctx.getImageData(0, 0, 1024, 512).data);
}

// Earth-fixed sun vector from local east, north and up at the prime meridian.
export function paint(canvas: HTMLCanvasElement, flat: boolean, center: number, date: Date, events: Quake[]) {
  const { azimuth, altitude } = getPosition(date, 0, 0);
  const east = Math.sin(azimuth * rad) * Math.cos(altitude * rad);
  const north = Math.cos(azimuth * rad) * Math.cos(altitude * rad);
  const up = Math.sin(altitude * rad);
  const w = canvas.width,
    h = canvas.height,
    ctx = canvas.getContext('2d')!;
  const image = ctx.createImageData(w, h),
    pixels = image.data,
    map = land();
  for (let y = 0; y < h; y++) {
    const v = 1 - (2 * (y + 0.5)) / h;
    const lat = flat ? (v * Math.PI) / 2 : Math.asin(v);
    const cos = Math.cos(lat),
      sin = Math.sin(lat);
    const row = Math.min(511, Math.floor((0.5 - lat / Math.PI) * 512));
    for (let x = 0; x < w; x++) {
      const u = (2 * (x + 0.5)) / w - 1;
      if (!flat && u * u + v * v > 1) continue;
      const lon = flat ? u * Math.PI : Math.asin(u / cos) + center * rad;
      const sun = sin * north + cos * (Math.sin(lon) * east + Math.cos(lon) * up);
      const light = Math.max(0, Math.min(1, 0.45 + sun * 4)) * (0.68 + 0.32 * Math.max(0, sun));
      const col = Math.floor((0.5 + lon / (2 * Math.PI)) * 1024) & 1023;
      const coast = map[4 * (row * 1024 + col) + 3]! / 255;
      const rim = flat ? 0 : Math.pow(u * u + v * v, 6);
      const i = 4 * (y * w + x);
      pixels[i] = 12 + coast * 34 + light * (19 + 70 * coast) + rim * 42;
      pixels[i + 1] = 19 + coast * 28 + light * (69 + 97 * coast) + rim * 54;
      pixels[i + 2] = 48 + coast * 45 + light * (105 + 10 * coast) + rim * 76;
      pixels[i + 3] = 255;
    }
  }
  ctx.putImageData(image, 0, 0);
  if (flat) {
    ctx.fillStyle = '#ffe7a3';
    ctx.beginPath();
    ctx.arc(
      (0.5 + Math.atan2(east, up) / (2 * Math.PI)) * w,
      (0.5 - Math.asin(north) / Math.PI) * h,
      7,
      0,
      2 * Math.PI
    );
    ctx.fill();
    return;
  }
  for (const q of events) {
    const a = (q.lon - center) * rad,
      b = q.lat * rad;
    if (Math.cos(a) < 0) continue;
    ctx.beginPath();
    ctx.arc(
      ((1 + Math.cos(b) * Math.sin(a)) * w) / 2,
      ((1 - Math.sin(b)) * h) / 2,
      Math.max(2, q.mag - 1),
      0,
      2 * Math.PI
    );
    ctx.strokeStyle = '#532e43';
    ctx.lineWidth = 1.5;
    ctx.stroke();
    ctx.fillStyle = q.mag >= 5 ? '#ff8064' : '#ffda81';
    ctx.fill();
  }
}
