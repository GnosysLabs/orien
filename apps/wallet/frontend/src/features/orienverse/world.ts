import type { Face } from '../../services/community.ts';
import type { PetFace } from '../../services/pets.ts';

export type Resident = Pick<PetFace, 'seed' | 'stage' | 'outfit'> & {
  plot: number;
  name: string | null;
  owner?: Pick<Face, 'name' | 'picture' | 'look'>;
};
export type World = {
  layout: 1;
  time: number;
  district: number;
  districts: number;
  mine: number | null;
  residents: Resident[];
};
export const size = 40,
  W = 1330,
  H = 920;
export const districtOf = (plot: number) => Math.floor((plot - 1) / size);
export type Point = { x: number; y: number };
type Tag = 'road' | 'home' | 'garden' | 'mill' | 'fish' | 'market' | 'bakery' | 'picnic' | 'music' | 'flowers';
export type Place = Point & { tag: Tag; near: Place[]; i: number };
const { floor, round: rnd, sin, cos, hypot, abs, min, max } = Math;
export const limit = (v: number, a: number, b: number) => max(a, min(b, v));
export const river = (y: number) => 709 + 25 * sin((y - 450) / 53) + 8 * sin((y - 458) / 22);
export const width = (y: number) => 29 + 5 * sin(y / 29) + 3 * cos(y / 13);

export function dice(seed: number) {
  function random() {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  }
  const r = (n: number) => floor(random() * n);
  function pick<T>(a: readonly T[]) {
    return a[r(a.length)]!;
  }
  return { r, pick, random };
}

// Layout 1. Positions depend on the neighborhood alone. Empty or hidden
// plots stay reserved, regardless of the order the residents arrive in.
export function layout(district: number) {
  const { r, pick } = dice(2614 + district);
  const X = [176, 358, 527, 634, 794, 962, 1144],
    Y = [193, 455, 717];
  const nodes: Place[] = [],
    paths: [Place, Place, number][] = [],
    buildings: [Place, number][] = [],
    ducks: [number, number][] = [];
  function node(x: number, y: number, tag: Tag = 'road') {
    let n: Place = { x, y, tag, near: [], i: nodes.length };
    nodes.push(n);
    return n;
  }
  function join(a: Place, b: Place, w = 8) {
    a.near.push(b);
    b.near.push(a);
    paths.push([a, b, w]);
  }
  const towns: Place[][] = [];
  for (let [j, y] of Y.entries()) {
    let row = X.map((x, i) => node(x + (i === 3 || i === 4 ? 0 : r(17) - 8), y + ([3, 4].includes(i) ? 0 : r(29) - 14)));
    towns.push(row);
    for (let i = 0; i < row.length; i++) {
      let a = row[i]!,
        b = row[i + 1];
      if (b) join(a, b, i === 3 ? 8 : 10);
      if (j > 0 && i !== 3 && i !== 4) {
        let prev = towns[j - 1]![i]!,
          mid = node(a.x + r(19) - 9, y - 130);
        let side = node(a.x + 47, a.y - 84),
          turn = node(a.x + 47, a.y);
        join(prev, mid);
        join(mid, side, 6);
        join(side, turn, 6);
        join(turn, a, 6);
        let dest = node(mid.x - 62, mid.y, 'home');
        join(mid, dest, 5);
        buildings.push([dest, pick([0, 1, 2, 3])]);
      }
      if (i !== 3) {
        let top = node(
          a.x + (i === 4 ? 14 : r(15) - 7),
          a.y - 32 - r(12),
          i === 4 && j === 1 ? 'mill' : i === 2 && j === 1 ? 'bakery' : 'home',
        );
        join(a, top, 5);
        buildings.push([top, top.tag === 'mill' ? 4 : top.tag === 'bakery' ? 0 : 1 + r(3)]);
      }
      if (i === 3) {
        let m = node(a.x - 22, y - 30, 'market');
        join(a, m, 6);
        buildings.push([m, 5]);
        let f = node(a.x - 1, y + 46, 'road');
        join(a, f, 5);
        let d = node(rnd(river(y + 46) - width(y + 46) + 6), y + 46, 'fish');
        join(f, d, 5);
        ducks.push([d.x + 14, d.y + 12]);
      }
      if ([0, 1, 2, 4, 5, 6].includes(i)) {
        let stop = node(
          a.x + (i === 4 ? 38 : r(57) - 28),
          a.y + 40 + r(20),
          pick(['picnic', 'garden', 'music', 'flowers'] as const),
        );
        join(a, stop, 4);
      }
    }
  }
  for (let j of [0, 2])
    for (let i of [0, 1, 2, 4, 5, 6]) {
      let a = towns[j]![i]!,
        b = node(a.x + (i === 4 ? 112 : 48), a.y),
        d = node(b.x, j ? 847 : 83, 'home');
      join(a, b, 5);
      join(b, d, 5);
      buildings.push([d, r(4)]);
    }
  // The bakery and mill are public. Give the first two residents cottages
  // of their own on either side of the main bridge.
  for (const [x, column] of [[453, 2], [878, 4]] as const) {
    const turn = node(x, 455);
    const cottage = node(x, 418, 'home');
    join(towns[1]![column]!, turn, 6);
    join(turn, cottage, 5);
    buildings.push([cottage, 1 + r(3)]);
  }
  const homes = nodes.filter((n) => n.tag === 'home');
  const distance = (n: Point) => (n.x - 670) ** 2 + (n.y - 440) ** 2;
  homes.sort((a, b) => distance(a) - distance(b) || a.i - b.i);
  return { homes, nodes, paths, buildings, towns, ducks };
}
export type Layout = ReturnType<typeof layout>;
export type Walker = {
  resident: Resident;
  home: Place;
  pos: Point;
  n: Place;
  walking: boolean;
  flip: boolean;
  returning: boolean;
  friend?: Walker;
};
type Trip = { stops: Place[]; distances: number[]; length: number };
function routes(home: Place) {
  const cost = new Map([[home, 0]]),
    prev = new Map<Place, Place>(),
    queue = [home];
  while (queue.length) {
    const u = queue.shift()!;
    for (const v of u.near) {
      const d = cost.get(u)! + hypot(u.x - v.x, u.y - v.y);
      if (d < (cost.get(v) ?? Infinity)) {
        prev.set(v, u);
        cost.set(v, d);
        queue.push(v);
      }
    }
  }
  const destinations: Trip[] = [];
  for (const [n, length] of cost) {
    if (n === home || n.tag === 'road' || n.tag === 'home' || length > 450) continue;
    const stops = [n];
    for (let u = n; u !== home; ) {
      u = prev.get(u)!;
      stops.unshift(u);
    }
    destinations.push({ stops, distances: stops.map((s) => cost.get(s)!), length });
  }
  return destinations;
}

// No local simulation history. Each trip starts and ends at home, with
// deterministic destinations and a phase offset so neighbors keep different hours.
export function journeys(map: Layout, residents: Resident[]) {
  const schedules = residents.map((resident) => {
    const home = map.homes[(resident.plot - 1) % size]!;
    const p: Walker = {
      resident,
      home,
      n: home,
      pos: { x: home.x, y: home.y },
      walking: false,
      returning: false,
      flip: false,
    };
    const trips = routes(home);
    const { r } = dice(resident.seed ^ Math.imul(resident.plot, 0x9e3779b9));
    const offset = r(120),
      speed = 14 + r(6);
    let cycle = 0;
    const plan = Array.from({ length: 16 }, () => {
      const trip = trips[r(trips.length)]!;
      const duration = max(5, trip.length / speed),
        start = cycle;
      cycle += duration * 2 + 21;
      return { trip, duration, start, end: cycle };
    });
    return { p, offset, cycle, plan };
  });
  const people = schedules.map((s) => s.p);
  return (seconds: number) => {
    for (const { p, offset, cycle, plan } of schedules) {
      const clock = (seconds + offset) % cycle;
      const { trip, duration, start: departure } = plan.find((item) => clock < item.end)!;
      const t = clock - departure;
      const visit = 13 + duration;
      const elapsed = t < duration ? t : t < visit ? duration : max(0, duration - (t - visit));
      // Thirteen seconds at each stop, eight at home between trips.
      const progress = limit(elapsed / duration, 0, 1);
      const d = progress * trip.length;
      let i = 1;
      while (i < trip.stops.length - 1 && trip.distances[i]! < d) i++;
      const a = trip.stops[i - 1]!,
        b = trip.stops[i]!,
        start = trip.distances[i - 1]!;
      const ratio = (d - start) / (trip.distances[i]! - start);
      p.pos.x = a.x + (b.x - a.x) * ratio;
      p.pos.y = a.y + (b.y - a.y) * ratio;
      p.walking = progress > 0 && progress < 1;
      p.returning = t >= visit && p.walking;
      p.n = progress === 0 ? p.home : trip.stops[trip.stops.length - 1]!;
      p.flip = p.walking && (p.returning ? b.x > a.x : b.x < a.x);
      p.friend = undefined;
    }
    separate(people);
    return people;
  };
}
function separate(people: Walker[]) {
  for (let pass = 0; pass < 4; pass++)
    for (let i = 0; i < people.length; i++) {
      const p = people[i]!,
        a = p.pos;
      for (let j = i + 1; j < people.length; j++) {
        const q = people[j]!,
          b = q.pos;
        if (abs(a.x - b.x) > 30 || abs(a.y - b.y) > 30) continue;
        const dock = (!p.walking && p.n.tag === 'fish') || (!q.walking && q.n.tag === 'fish');
        let dx = b.x - a.x,
          dy = b.y - a.y;
        if (dock && abs(dy) < 11) {
          dy = 0;
          dx = dx || 0.1;
        } else if (abs(dx) < 1 && abs(dy) < 1) dx = 1;
        const dist = hypot(dx, dy),
          space = p.resident.outfit?.back || q.resident.outfit?.back ? 27 : 23;
        if (dist >= space) continue;
        if (!p.friend && !q.friend && !p.walking && !q.walking && p.n === q.n) {
          p.friend = q;
          q.friend = p;
          p.flip = dx < 0;
          q.flip = !p.flip;
        }
        const push = (0.5 * (space - dist)) / dist;
        a.x -= dx * push;
        b.x += dx * push;
        a.y -= dy * push;
        b.y += dy * push;
      }
      if (p.n.tag === 'fish' && !p.walking) a.x = min(a.x, p.n.x + 4);
    }
}
