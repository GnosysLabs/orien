const { round: rnd, sqrt, max, abs } = Math;
export function layer(w: number, h: number) {
  let a = document.createElement('canvas');
  a.width = w;
  a.height = h;
  return a.getContext('2d')!;
}
export const bark = '#653e3e',
  ink = '#402e40',
  wood = '#b56a42',
  lite = '#ffcf79',
  leaf = '#40824b',
  cream = '#fff2b3',
  shade = '#497b51',
  red = '#ce4741';
// World units stay fixed. Snap the two ends of each stroke independently
// so adjacent tiles share one device-pixel edge at fractional zooms.
export function paint(g: CanvasRenderingContext2D, scale = 1) {
  const pen = { scale, box, disk, line, pixel, g };
  function pixel(v: number) {
    return rnd(v * pen.scale);
  }
  function box(x: number, y: number, w: number, h: number, c: string) {
    const left = pixel(x),
      top = pixel(y);
    g.fillStyle = c;
    g.fillRect(left, top, max(1, pixel(x + w) - left), max(1, pixel(y + h) - top));
  }
  function disk(x: number, y: number, a: number, b: number, c: string) {
    const step = 1 / Math.min(3, max(1, rnd(pen.scale)));
    const rows = rnd((2 * b + 1) / step);
    g.fillStyle = c;
    for (let i = 0; i < rows; i++) {
      const v = y - b + i * step;
      const dy = (i + 0.5) * step - b - 0.5;
      const k = (a + 0.5) * sqrt(max(0, 1 - (dy / (b + 0.5)) ** 2));
      const left = pixel(x + 0.5 - k),
        top = pixel(v);
      g.fillRect(left, top, pixel(x + 0.5 + k) - left, pixel(v + step) - top);
    }
  }
  function line(x: number, y: number, u: number, v: number, c: string, size = 1) {
    const n = Math.ceil(max(abs(u - x), abs(v - y), 1) * Math.min(3, pen.scale));
    for (let i = 0; i <= n; i++) box(x + ((u - x) * i) / n, y + ((v - y) * i) / n, size, size, c);
  }
  return pen;
}
