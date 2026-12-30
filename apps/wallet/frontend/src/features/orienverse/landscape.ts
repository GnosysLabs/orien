import { looks } from '../pets/orien.ts';
import {
  pathKey,
  sites,
  dice,
  W,
  H,
  border,
  width,
  river,
  limit,
  homeOfPlot,
  type Place,
  type Layout,
  type World,
  type Season,
} from './world.ts';
import { paint, layer, bark, ink, wood, lite, leaf, cream, shade, red } from './paint.ts';
const { round: rnd, abs, sin, cos, sqrt, hypot, PI } = Math;
type Pair = [number, number];
// Pre-render the static pixel art once per neighborhood. Drawing the same
// terrain under each vacant plot keeps the forest stable as houses appear.
// It takes seconds: each `yield`, of the canvas so far, is a place to stop
// for a moment (terrain.ts). What is kept from it is keyed there by all it
// depends on.
export function* landscape(
  map: Layout,
  world: World,
  season: Season = 'spring',
  wear = new Map<number, number>(),
  turn = Math.floor(world.time / 90000),
  detail = 3,
) {
  const winter = season === 'winter',
    fall = season === 'autumn';
  const { paths, buildings, nodes, towns, ducks, homes } = map;
  const residents = new Map(world.residents.map((r) => [homes[homeOfPlot(r.plot)]!, r]));
  // Phones use two samples per unit to stay within mobile canvas budgets.
  const land = layer((W + 2 * border) * detail, (H + 2 * border) * detail),
    { box, line, disk } = paint(land, detail);
  land.translate(border * detail, border * detail);
  const smokes: Pair[] = [],
    mills: Pair[] = [],
    blooms: Pair[] = [],
    sparkles: [number, number, number][] = [],
    noTree: [number, number, number, number][] = [[map.green.x, map.green.y, 62, 49]];
  if (world.village) for (const { x, y } of Object.values(sites)) noTree.push([x, y - 25, 38, 40]);
  const lights: [Place, number][] = [];
  const Y = [193, 455, 717];
  let { r, pick, random } = dice(14834 + world.district);
  const water = (x: number, y: number, margin = 0) => Math.abs(x - river(y)) < width(y) + margin;
  // Meadow, broad shifts in the grass and little clusters of wildflowers.
  const meadow = {
    spring: ['#91c958', '#86c454', '#85c254', '#96cd5a', '#9bce5a', '#8cc658'],
    summer: ['#74bf59', '#76c85d', '#70b951', '#77c75e', '#87cf57', '#74bb55'],
    autumn: ['#d4b558', '#d2ac51', '#c5ac4b', '#e3c063', '#cdb457', '#d7b85e'],
    winter: ['#d8eff4', '#cde7ef', '#d1e9ef', '#e4f4fa', '#cde8f2', '#d5eff9'],
  }[season];
  box(-border, -border, W + 2 * border, H + 2 * border, meadow[0]!);
  for (let i = 0; i < 4000; i++) {
    let x = r(W),
      y = r(H);
    disk(x, y, r(29) + 4, r(15) + 2, pick(meadow));
    if (i % 100 === 0) yield land.canvas;
  }
  function flower(x: number, y: number, c: string) {
    if (winter) {
      box(x, y, 1, 1, '#fff');
      return;
    }
    box(x + 1 / 3, y, 1 / 3, 3, leaf);
    line(x - 2 / 3, y + 1, x, y + 5 / 3, leaf, 2 / 3);
    line(x + 1 / 3, y + 2, x + 1, y + 4 / 3, '#4a983c', 2 / 3);
    for (const [dx, dy] of [
      [0, -1],
      [1, 0],
      [-1, 0],
      [0, 1],
    ] as const)
      disk(x + dx, y + dy - 2 / 3, 0.15, 0.15, c);
    box(x, y - 1, 1, 1, '#ffb93f');
    box(x, y - 1, 2 / 3, 1 / 3, cream);
  }
  for (let i = 0; i < 34000; i++) {
    if (i % 200 === 0) yield land.canvas;
    let x = r(W),
      y = r(H),
      c = pick(
        winter
          ? ['#b4d8eb', '#ecfaff', '#fff']
          : fall
            ? ['#c69545', '#e9d272', '#bda143']
            : ['#72b553', '#bddd68', '#aedf64', '#72b553', '#5fa14c'],
      );
    const blade = r(3) + 1;
    box(x, y, blade, 2 / 3, c);
    if (r(5) === 0) {
      line(x + 2 / 3, y, x, y - 1, c, 2 / 3);
      line(x + blade - 1, y, x + blade - 1 / 3, y - 4 / 3, c, 2 / 3);
    }
    if (i < 1300) {
      let hue = pick(['#ffffcb', '#ffe76b', '#ff96a1', '#f9efb2', '#b8adff']);
      for (let j = 0; j < 4; j++) flower(x + r(13), y + r(9), hue);
    }
  }
  const edge = dice(4923 + world.district);
  for (let y = -border; y < H + border; y++) {
    if (y % 20 === 0) yield land.canvas;
    const outer = y < 0 || y >= H;
    const ripple = (outer ? edge.r(3) : r(3)) * 0.55;
    for (let row = 0; row < detail; row++) {
      const v = y + row / detail,
        a = river(v),
        b = width(v) + ripple;
      for (let [n, c] of [
        [6, winter ? '#effaff' : fall ? '#b08744' : '#71af52'],
        [4, '#538a4c'],
        [3, '#a2734e'],
        [1, '#e5ad67'],
        [0, winter ? '#ecfaff' : '#88dfbb'],
        [-2, winter ? '#a5e9f9' : '#4fc9bc'],
        [-5, '#30adc1'],
        [-10, '#2399b9'],
      ] as const)
        box(a - b - n, v, 2 * (b + n), 1 / detail, c);
    }
    if (outer) continue;
    const a = river(y),
      b = width(y) + ripple;
    for (let i = 0; i < 3; i++) box(a - b + r(2 * b - 8) + 2, y, r(7) + 1, 1, pick(['#56c8cd', '#3ab9bf', '#259db3']));
    if (r(4) === 0) {
      const x = a + r(38) - 19,
        phase = r(100);
      if (!Y.some((bridge) => abs(y - bridge) < 17 || (x < a + 9 && abs(y - bridge - 46) < 15)))
        sparkles.push([x, y, phase]);
    }
  }
  for (let i = 0; i < 180; i++) {
    let y = r(H),
      x = river(y) + pick([-1, 1]) * (width(y) - r(6));
    disk(x, y, 3, 1, '#238884');
    box(x - 2, y - 1, 4, 1, '#99ce54');
    if (!r(4)) flower(x, y - 2, '#ffa3bc');
  }
  // Fill all of the paths over their borders so intersections join cleanly.
  const pathFill: [number, number, number, number][] = [];
  function road(a: Place, b: Place, w: number) {
    let length = hypot(b.x - a.x, b.y - a.y);
    for (let t = 0; t < length; t += 2) {
      let x = a.x + ((b.x - a.x) * t) / length,
        y = a.y + ((b.y - a.y) * t) / length;
      if (water(x, y, w + 2)) continue;
      disk(x, y, w + r(3), w - 1 + r(2), '#d5ad65');
    }
    for (let t = 0; t < length; t++) {
      let x = a.x + ((b.x - a.x) * t) / length,
        y = a.y + ((b.y - a.y) * t) / length;
      if (!water(x, y, w + 2)) pathFill.push([x, y, w + r(2) - 1, w - 2 + r(2)]);
    }
  }
  for (const v of paths) {
    road(...v);
    yield land.canvas;
  }
  for (const [i, spot] of pathFill.entries()) {
    disk(...spot, '#f2cf84');
    if (i % 200 === 0) yield land.canvas;
  }
  for (let [a, b, w] of paths) {
    yield land.canvas;
    for (let i = 0; i < hypot(a.x - b.x, a.y - b.y); i++) {
      let k = random(),
        x = a.x + (b.x - a.x) * k + r(w * 2) - w,
        y = a.y + (b.y - a.y) * k + r(w * 2) - w;
      if (!water(x, y, w + 1)) box(x, y, r(3) + 1, 1, pick(['#e8b96e', '#e3b46c', '#ffe19a']));
    }
  }
  // Let the packed center widen with use. Leave the river and bridges
  // alone, and keep the scenery RNG independent of traffic.
  for (const [a, b, w] of paths) {
    const count = wear.get(pathKey(a, b)) ?? 0;
    if (count < 2) continue;
    yield land.canvas;
    const radius = Math.min(w - 1, 1 + Math.floor(Math.sqrt(count)));
    const length = hypot(a.x - b.x, a.y - b.y);
    for (let i = 0; i < length; i += 2) {
      const u = a.x + ((b.x - a.x) * i) / length,
        v = a.y + ((b.y - a.y) * i) / length;
      if (water(u, v, w + 2)) continue;
      disk(u, v, radius, radius - 1, '#e7b56f');
      if ((i + a.i) % 7 === 0) box(u - 1, v, 2, 1, '#d49f60');
    }
  }
  // Short gravel approaches connect the civic clearings to the roads.
  // They are scenery, so they never change an existing route or plot ID.
  if (world.village)
    for (const site of Object.values(sites)) {
      const closest = nodes
        .filter((n) => n.tag === 'road' || n.tag === 'home')
        .sort((a, b) => hypot(site.x - a.x, site.y - a.y) - hypot(site.x - b.x, site.y - b.y))[0]!;
      const distance = hypot(site.x - closest.x, site.y - closest.y);
      for (let i = 0; i < distance; i += 3) {
        const k = i / distance;
        const x = site.x + (closest.x - site.x) * k,
          y = site.y + (closest.y - site.y) * k + sin(PI * k) * 7;
        if (water(x, y, 5)) continue;
        disk(x, y, 4, 3, '#ebc47e');
        box(x + sin(i) * 3, y, 2, 1, '#ffe29c');
        if (i % 12 === 0) noTree.push([x, y, 5, 5]);
      }
    }
  function fence(x: number, y: number, n: number) {
    box(x, y - 5, n, 2, bark);
    box(x, y - 6, n, 1, lite);
    box(x, y - 3, n, 1, wood);
    for (let i = 0; i <= n; i += 9) {
      box(x + i - 1, y - 8, 4, 9, bark);
      box(x + i, y - 7, 2, 7, wood);
      box(x + i - 1, y - 8, 4, 2, lite);
    }
  }
  function plank(x: number, y: number, n: number, bridge: boolean) {
    box(x - 2, y - 9, n + 4, 23, '#236873');
    box(x - 2, y - 10, n + 4, 21, ink);
    for (let i = 0; i < n; i += 5) {
      box(x + i, y - 9, 4, 19, pick(['#ca7a47', '#b76b44', '#db9050']));
      box(x + i, y - 9, 1, 19, '#ffbc67');
      for (const dy of [-7, 7]) {
        box(x + i + 2, y + dy, 1, 1, bark);
        box(x + i + 2, y + dy, 2 / 3, 1 / 3, lite);
      }
      box(x + i + 2, y - 6 + r(9), 1, 4, '#a45c40');
    }
    if (bridge) {
      fence(x, y - 7, n);
      fence(x, y + 10, n);
    } else for (let i of [-9, 9]) box(x + n - 3, y + i - 4, 4, 6, bark);
  }
  for (let [j, y] of Y.entries()) {
    let l = rnd(river(y) - width(y)) - 19;
    plank(l, y, 108, true);
    let d = ducks[j]!;
    plank(644, y + 46, rnd(d[0] - 644) - 4, false);
  }
  function plot(x: number, y: number, n: number, m: number, gold: number) {
    noTree.push([x + n / 2, y + m / 2, n / 2 + 6, m / 2 + 3]);
    box(x - 2, y - 2, n + 4, m + 4, '#78aa44');
    box(x, y, n, m, '#ac6744');
    for (let i = 0; i < m; i += 6) {
      box(x, y + i, n, 2, '#7f503e');
      for (let j = 2; j < n - 2; j += gold ? 3 : 6) {
        let xx = x + j,
          yy = y + i + r(2);
        if (gold) {
          box(xx, yy - 4, 1, 6, '#ffdb59');
          box(xx - 1, yy - 4, 3, 3, pick(['#ffed75', '#f4a636', '#e39030']));
          box(xx, yy - 5, 1, 2, cream);
        } else {
          disk(xx, yy, 2, 2, '#38653c');
          box(xx - 2, yy - 2, 4, 2, '#76b53e');
          box(xx - 1, yy - 2, 2, 2, '#ec5e33');
          box(xx, yy - 3, 1, 1, '#faff83');
        }
      }
    }
    fence(x, y + m + 3, n);
  }
  for (const [j, a] of towns.entries()) {
    for (let i of [0, 1, 2, 4, 5, 6]) {
      let t = a[i]!,
        dx = i === 4 ? 51 : -92;
      // Keep the doorsteps of both bridge cottages clear of crops and fences.
      if (i === 5 || (j === 1 && (i === 2 || i === 4))) continue;
      plot(t.x + dx, t.y - 61, 45, 36, (i + j) % 2);
      yield land.canvas;
    }
  }
  const roofs: [string, string, string, string][] = [
    ['#872f3d', '#c54238', '#f36a3a', '#ffab52'],
    ['#25445b', '#28647a', '#3d9c9b', '#74d5b4'],
    ['#513057', '#794477', '#ab6191', '#fa9a9f'],
    ['#8c4531', '#c77b31', '#efa736', '#ffe886'],
  ];
  function windowpane(x: number, y: number) {
    box(x - 6, y - 6, 12, 13, bark);
    box(x - 4, y - 5, 8, 10, '#534463');
    box(x - 4, y - 4, 8, 8, '#ffb447');
    box(x - 3, y - 4, 6, 6, cream);
    for (const dx of [-4, 1]) {
      line(x + dx, y - 2, x + dx + 2, y - 4, '#fff7cd', 2 / 3);
      line(x + dx, y + 3, x + dx + 2, y + 1, '#ffdb7d', 2 / 3);
    }
    box(x - 1, y - 6, 2, 11, wood);
    box(x - 5, y - 1, 10, 1, wood);
    box(x - 7, y + 5, 14, 2, bark);
    box(x - 7, y + 4, 14, 1, lite);
  }
  function shrub(x: number, y: number, a = 7) {
    disk(x, y, a + 2, 3, shade);
    disk(x, y - 3, a, 5, '#23644a');
    disk(x - 1, y - 5, a - 1, 4, '#368548');
    disk(x - 2, y - 7, a - 3, 3, '#68ac40');
    for (let j = 0; j < 6; j++) box(x + r(a * 2) - a, y - r(6) - 4, 2, 1, pick(['#adda56', '#7fc83f', '#489c3c']));
  }
  function house(t: Place, type: number) {
    let x = t.x,
      y = t.y - 7;
    if (type === 5) {
      y -= 5;
      disk(x + 2, y, 21, 5, shade);
      for (let i of [-14, 12]) box(x + i, y - 20, 3, 20, bark);
      box(x - 16, y - 7, 32, 9, ink);
      box(x - 15, y - 6, 30, 6, wood);
      box(x - 15, y - 5, 30, 1, lite);
      for (let i = -13; i < 15; i += 5) {
        disk(x + i, y - 9, 2, 2, i < 0 ? '#ee503d' : '#ffa431');
        box(x + i - 1, y - 11, 2, 1, leaf);
      }
      for (let i = 0; i < 7; i++) {
        let xx = x - 17 + i * 5;
        box(xx - 1, y - 24, 7, 12, bark);
        box(xx, y - 23, 5, 9, i % 2 ? cream : '#f15a48');
        box(xx, y - 17, 5, 4, i % 2 ? '#e7b774' : '#bc3b40');
        box(xx + 1, y - 13, 3, 1, i % 2 ? cream : red);
      }
      return;
    }
    let mill = type === 4,
      [edge, dark, mid, lit] = roofs[mill ? 1 : type]!,
      w = mill ? 20 : 25;
    disk(x + 6, y, w + 9, 7, shade);
    box(x - w, y - 31, 2 * w, 33, ink);
    box(x - w + 2, y - 30, 2 * w - 4, 30, '#ffe2a0');
    box(x - w + 2, y - 30, 2 * w - 4, 16, '#e3a565');
    box(x - w + 1, y - 4, 2 * w - 2, 4, '#995440');
    for (let i = -w + 3; i < w - 3; i += 6) box(x + i, y - 3, 5, 2, '#c48151');
    for (let i of [-w + 1, w - 4, -8, 6]) {
      box(x + i, y - 24, 3, 22, bark);
      box(x + i, y - 23, 1, 20, wood);
    }
    box(x - 6, y - 15, 12, 16, ink);
    box(x - 5, y - 14, 10, 14, wood);
    box(x - 5, y - 14, 10, 3, bark);
    box(x + 2, y - 7, 2, 2, lite);
    for (let i = -3; i <= 3; i += 2) {
      box(x + i, y - 11, 1 / 3, 11, '#8c483a');
      box(x + i + 1 / 3, y - 11, 1 / 3, 11, '#d68e53');
    }
    for (const dy of [-10, -3]) {
      box(x - 5, y + dy, 2, 1, bark);
      box(x - 4, y + dy, 1 / 3, 1 / 3, cream);
    }
    disk(x + 2.5, y - 6, 0.8, 0.8, bark);
    disk(x + 2.5, y - 6.3, 0.45, 0.45, lite);
    box(x + 2.5, y - 6.6, 2 / 3, 2 / 3, cream);
    for (let i of [-1, 1]) windowpane(x + i * (mill ? 13 : 16), y - 12);
    let h = mill ? 34 : 22;
    if (!mill) {
      box(x + 10, y - 48, 8, 20, bark);
      box(x + 11, y - 47, 5, 19, '#c37857');
      box(x + 9, y - 49, 10, 4, ink);
      box(x + 10, y - 48, 8, 2, '#e59b66');
      for (let i = 0; i < 4; i++) {
        box(x + 11, y - 45 + i * 3, 5, 1 / 3, '#944a38');
        box(x + 12 + (i % 2) * 2, y - 45 + i * 3, 1 / 3, 3, '#944a38');
      }
      smokes.push([x + 14, y - 49]);
    }
    let by = y - 21;
    box(x - w - 5, by, 2 * w + 10, 3, ink);
    for (let row = 0; row < h * detail; row++) {
      const i = row / detail,
        yy = by - i,
        step = 1 / detail;
      const hw = (w + 5) * (1 - (i / h) * (mill ? 0.92 : 0.61));
      const band = i % 5;
      box(x - hw - 1, yy, 2 * hw + 3, step, ink);
      box(x - hw + 1, yy, 2 * hw - 1, step, band < 1 ? edge : band < 2 ? dark : mid);
      for (let j = -w + (Math.floor(i / 5) % 2) * 3; j < hw - 3; j += 6) {
        if (j < -hw + 2) continue;
        if (band >= 1) box(x + j, yy, 2 / 3, step, dark);
        if (band >= 2 && band < 3) box(x + j + 2 / 3, yy, Math.min(4, hw - j - 2), step, lit);
      }
      box(x - hw, yy, 2, step, lit);
      box(x + hw - 2, yy, 3, step, dark);
    }
    if (!mill) {
      box(x - 12, by - h - 1, 25, 3, edge);
      box(x - 11, by - h - 1, 23, 1, lit);
      box(x - 8, by - 5, 16, 9, bark);
      box(x - 7, by - 6, 14, 9, '#e7b36f');
      windowpane(x, by - 4);
      for (let i = 0; i <= 11 * detail; i++) {
        let k = 11 - i / detail,
          yy = by - 8 - i / detail;
        box(x - k - 2, yy, 2 * k + 5, 1 / detail, ink);
        box(x - k, yy, 2 * k + 1, 1 / detail, i % (3 * detail) >= detail ? lite : wood);
        box(x - k - 1, yy, 2, 1 / detail, lit);
        box(x + k, yy, 2, 1 / detail, dark);
      }
      disk(x, by - 11, 3, 3, bark);
      disk(x, by - 11, 2, 2, cream);
    } else mills.push([x, by - 14]);
    if (type === 0) {
      for (let i = -3; i <= 3; i++) {
        box(x + i * 4 - 2, y - 18, 4, 5, i % 2 ? red : cream);
        box(x + i * 4 - 1, y - 13, 3, 1, i % 2 ? red : cream);
      }
      box(x - 31, y - 20, 2, 22, bark);
      box(x - 35, y - 18, 12, 10, bark);
      disk(x - 29, y - 13, 4, 2, '#ffbd51');
      box(x - 31, y - 15, 1, 3, cream);
      box(x - 28, y - 15, 1, 3, cream);
    }
    for (let k of [-1, 1]) {
      shrub(x + k * w, y, 6);
      for (let j = 0; j < 6; j++) flower(x + k * 13 + r(8) - 4, y + r(4) - 3, pick(['#ff6359', '#fff8be', '#ffa5bf']));
    }
    box(x - 7, y + 1, 14, 2, '#996245');
    box(x - 7, y + 1, 14, 1, lite);
  }
  function picnic(n: Place) {
    let x = n.x,
      y = n.y;
    if (n.tag === 'picnic') {
      for (let j = 0; j < 4; j++)
        for (let i = 0; i < 6; i++) box(x - 12 + i * 4, y - 6 + j * 3, 4, 3, (i + j) % 2 ? '#fff2c0' : '#e36457');
      box(x - 10, y - 6, 7, 4, bark);
      box(x - 9, y - 7, 5, 4, lite);
    } else if (n.tag === 'garden' || n.tag === 'flowers') {
      for (let i = -15; i <= 15; i += 3)
        for (let j = 0; j < 3; j++)
          flower(x + i, y - 6 - j * 3 + r(3), pick(['#ff7566', '#fff3bd', '#ffbc43', '#e68aff']));
    } else if (n.tag === 'music') {
      for (let k of [-9, 7]) box(x + k, y - 7, 2, 5, bark);
      box(x - 11, y - 12, 22, 6, bark);
      box(x - 11, y - 11, 22, 3, wood);
      box(x - 11, y - 6, 22, 2, lite);
    }
  }
  nodes.forEach(picnic);
  function post(x: number, y: number) {
    box(x - 1, y - 13, 3, 14, bark);
    box(x, y - 12, 1, 11, wood);
    box(x - 5, y - 13, 11, 6, bark);
    box(x - 4, y - 12, 9, 4, lite);
    box(x - 2, y - 11, 4, 1, wood);
    line(x + 1, y - 12, x + 2.5, y - 10.5, wood, 2 / 3);
    line(x + 1, y - 9, x + 2.5, y - 10.5, wood, 2 / 3);
  }
  for (const row of towns)
    for (const a of row) {
      // Keep the entire sign clear of traffic, including diagonal paths.
      for (const dx of [20, -20, 32, -32]) {
        const x = a.x + dx,
          y = a.y + 24;
        if (paths.some(([p, q]) => gap(x, y - 6, p, q) < 17)) continue;
        if (abs(x - map.green.x) < 62 && abs(y - map.green.y) < 48) continue;
        post(x, y);
        noTree.push([x, y - 6, 6, 8]);
        break;
      }
    }
  for (const n of nodes) {
    if (n.tag === 'picnic') noTree.push([n.x, n.y + 5, 38, 24]);
    else if (n.tag === 'music' || n.tag === 'garden' || n.tag === 'flowers') noTree.push([n.x, n.y, 21, 15]);
  }
  function tree(x: number, y: number, k: number) {
    const canopy = (
      [
        ['#1b5947', '#20724d', '#389849', '#79bd43', '#aed955'],
        ['#194f51', '#236652', '#26875a', '#4dac57', '#85cb5c'],
        ['#783f56', '#b84d63', '#e66a7d', '#ff9c99', '#ffdbad'],
        ['#2a5843', '#367144', '#639735', '#a6c342', '#e1db53'],
      ] as const
    )[season === 'summer' && k === 2 ? 0 : k]!;
    const [base, low, body, top, shine]: readonly [string, string, string, string, string] = winter
      ? k % 2
        ? ['#274962', '#35707a', '#7bb8c1', '#b9e4ef', '#f5ffff']
        : ['#21574f', '#388271', '#73ad98', '#ceeaf0', '#fff']
      : fall && k !== 1
        ? k === 0
          ? ['#823e30', '#b25b32', '#db8336', '#f7ad39', '#ffe37c']
          : ['#733944', '#a83a35', '#d85933', '#ed8140', '#ffb352']
        : canopy;
    const a = r(6) + 13;
    let cy = y - a - 10;
    disk(x + 3, y, a + 1, 5, shade);
    disk(x + 2, y, a - 5, 3, '#366840');
    box(x - 4, y - 21, 9, 22, ink);
    box(x - 3, y - 20, 6, 21, bark);
    box(x - 3, y - 12, 2, 11, '#9c5638');
    line(x - 4, y - 4, x - 7, y, bark, 2);
    line(x + 2, y - 4, x + 6, y, bark, 2);
    for (let s of [-1, 1]) line(x, y - 9, x + s * 10, y - 17, bark, 3);
    disk(x, cy, a, a, base);
    for (let j = 0; j < 8; j++) {
      let d = (j * PI) / 4;
      disk(x + rnd(cos(d) * a * 0.79), cy + rnd(sin(d) * a * 0.73), 7, 7, base);
    }
    for (let j = 0; j < 18; j++) {
      let d = random() * 2 * PI,
        b = sqrt(random()) * a * 0.85,
        xx = x + rnd(cos(d) * b),
        yy = cy + rnd(sin(d) * b) - 1;
      disk(xx, yy, 6, 5, low);
      disk(xx - 1, yy - 2, 5, 4, body);
      if (yy < cy + 4) {
        disk(xx - 2, yy - 4, 4, 3, top);
        box(xx - 4, yy - 6, 3, 2, shine);
      }
    }
    for (let i = 0; i < 45; i++) {
      let d = random() * PI * 2,
        b = random() * a;
      let xx = x + cos(d) * b,
        yy = cy + sin(d) * b;
      box(xx, yy, 2 + r(2), 1 + r(2), yy < cy ? pick([top, shine, body]) : pick([body, low, top]));
    }
    if (k === 2 && season !== 'summer') blooms.push([x, cy]);
    if (k === 0 && !r(3))
      for (let j = 0; j < 6; j++) {
        let xx = x + r(22) - 11,
          yy = cy + r(17) - 8;
        disk(xx, yy, 2, 2, '#bc3734');
        box(xx - 1, yy - 1, 2, 2, '#ff8660');
      }
  }
  function gap(x: number, y: number, a: Place, b: Place) {
    let t = limit(((x - a.x) * (b.x - a.x) + (y - a.y) * (b.y - a.y)) / ((b.x - a.x) ** 2 + (b.y - a.y) ** 2), 0, 1);
    return hypot(a.x + (b.x - a.x) * t - x, a.y + (b.y - a.y) * t - y);
  }
  let forest: [number, number, number][] = [];
  for (let i = 0; i < 5400; i++) {
    if (i % 200 === 0) yield land.canvas;
    let x = r(W),
      y = r(H);
    if (
      water(x, y, 21) ||
      buildings.some(([n]) => abs(n.x - x) < 54 && y > n.y - 78 && y < n.y + 45) ||
      noTree.some(([u, v, a, b]) => abs(x - u) < a + 23 && abs(y - v - 23) < b + 30)
    )
      continue;
    if (paths.some(([a, b, w]) => gap(x, y - 23, a, b) < w + 36)) continue;
    if (forest.some(([u, v]) => abs(x - u) < 23 && abs(y - v) < 17)) continue;
    let k = x > 1030 || y < 250 ? pick([2, 2, 1, 0]) : pick([0, 0, 1, 1, 2, 3]);
    forest.push([x, y, k]);
  }
  // Continue the treeline without changing the random sequence inside town.
  const village = { r, pick, random };
  ({ r, pick, random } = edge);
  for (let y = -border; y < H + border + 40; y += 18)
    for (let x = -border; x < W + border + 20; x += 23) {
      const u = x + r(14),
        v = y + r(8);
      if (u >= 0 && u < W && v >= 0 && v < H) continue;
      if (!water(u, v, 22)) tree(u, v, r(4));
      yield land.canvas;
    }
  ({ r, pick, random } = village);
  const born = Object.values(world.village?.homes ?? {}).map((h) => h.born);
  const age = born.length ? Math.max(0, turn - Math.min(...born)) : 96;
  forest.sort((a, b) => a[1] - b[1]);
  for (const [x, y, k] of forest) {
    // Stagger young trees near occupied plots. Keep their footprint and
    // random sequence stable when a sapling becomes a full canopy.
    const home = homes.find((h) => abs(x - h.x) < 94 && abs(y - h.y) < 72);
    const plot = home && residents.get(home)?.plot;
    const planted = plot && world.village?.homes[plot]?.born;
    const days = (planted ? Math.max(0, turn - planted) : age) / 8;
    const growth = (x + y) % 4 === 0 ? limit(0.35 + days * 0.12, 0.35, 1) : 1;
    land.save();
    land.translate(x * detail, y * detail);
    land.scale(growth, growth);
    land.translate(-x * detail, -y * detail);
    tree(x, y, k);
    land.restore();
    yield land.canvas;
  }
  for (let i = 0; i < 650; i++) {
    if (i % 20 === 0) yield land.canvas;
    let x = r(W),
      y = r(H);
    if (
      water(x, y, 9) ||
      paths.some(([a, b, w]) => gap(x, y - 5, a, b) < w + 18) ||
      buildings.some(([n]) => abs(n.x - x) < 42 && abs(n.y - y + 25) < 39) ||
      noTree.some(([u, v, a, b]) => abs(x - u) < a + 10 && abs(y - v - 5) < b + 9)
    )
      continue;
    shrub(x, y);
  }
  for (const [n, type] of buildings) {
    const resident = residents.get(n);
    if (!resident && n.tag === 'home') continue;
    yield land.canvas;
    ({ r, pick, random } = dice(n.i * 33 + world.district));
    const built = resident && world.village?.homes[resident.plot];
    const age = built ? turn - built.born : 3;
    if (age < 2) {
      const { x, y } = n;
      disk(x, y - 6, 29, 7, shade);
      box(x - 25, y - 12, 51, 7, bark);
      for (const dx of [-23, -9, 8, 21]) box(x + dx, y - 34, 3, 27, wood);
      for (let i = 0; i < (age === 0 ? 2 : 5); i++) {
        box(x - 24, y - 14 - i * 4, 49, 4, bark);
        box(x - 24, y - 14 - i * 4, 49, 3, lite);
      }
      for (const s of [-1, 1]) line(x, y - 52, x + s * 29, y - 31, bark, 4);
      box(x - 5, y - 24, 11, 18, ink);
      for (const dx of [13, 21]) line(x + dx, y - 4, x + dx + 5, y - 37, wood, 2);
      for (let i = 0; i < 6; i++) box(x + 13 + i, y - 7 - i * 5, 9, 2, cream);
    } else {
      house(n, type);
      if (type !== 5) lights.push([n, type]);
    }
    if (!resident) continue;
    const color = looks(resident.seed).pal.b;
    let x = n.x + 12,
      y = n.y;
    box(x - 1, y - 7, 2, 8, bark);
    box(x - 4, y - 10, 8, 6, ink);
    box(x - 3, y - 9, 6, 4, color);
    box(x - 2, y - 9, 4, 1, cream);
    box(x - 2, y - 8, 4, 1 / 3, ink);
    box(x - 1, y - 7, 2, 1 / 3, bark);
    box(x + 2, y - 12, 1, 5, bark);
    box(x + 2, y - 12, 3, 2, red);
    if (age < 2) continue;
    if (winter) {
      disk(x + 10, y - 5, 5, 5, '#cbe6f6');
      disk(x + 10, y - 12, 4, 4, '#fff');
      box(x + 6, y - 9, 9, 2, red);
      box(x + 8, y - 13, 1, 1, ink);
      box(x + 11, y - 13, 1, 1, ink);
      box(x + 7, y - 11, 4, 1, '#f38322');
    } else if (fall) {
      for (const dx of [7, 11, 15]) disk(x + dx, y - 5, 3, 4, dx === 11 ? '#ff9a29' : '#ce5c20');
      box(x + 10, y - 11, 2, 3, leaf);
    } else {
      for (let j = 0; j < 9; j++) {
        const v = y - 34 + rnd(4 * sin((PI * j) / 8));
        box(x - 35 + j * 5, v, 5, 1, bark);
        if (season === 'spring') disk(x - 34 + j * 5, v + 1, 2, 2, j % 2 ? cream : '#ff92ad');
        else {
          box(x - 35 + j * 5, v + 1, 4, 3, [red, cream, '#51c7d5'][j % 3]!);
          box(x - 34 + j * 5, v + 4, 2, 1, cream);
        }
      }
    }
  }
  return { land: land.canvas, smokes, mills, blooms, sparkles, lights, ducks };
}
