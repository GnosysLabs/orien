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
export function paint(g: CanvasRenderingContext2D) {
  function box(x: number, y: number, w: number, h: number, c: string) {
    g.fillStyle = c;
    g.fillRect(rnd(x), rnd(y), rnd(w), rnd(h));
  }
  function disk(x: number, y: number, a: number, b: number, c: string) {
    for (let i = -b; i <= b; i++) {
      let k = rnd(a * sqrt(1 - (i * i) / (b + 0.35) ** 2));
      box(x - k, y + i, k * 2 + 1, 1, c);
    }
  }
  function line(x: number, y: number, u: number, v: number, c: string, size = 1) {
    let n = max(abs(u - x), abs(v - y), 1);
    for (let i = 0; i <= n; i++) box(x + ((u - x) * i) / n, y + ((v - y) * i) / n, size, size, c);
  }
  return { box, line, disk };
}
