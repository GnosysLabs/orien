import type { Face } from '../../services/community.ts';
import type { PetFace } from '../../services/pets.ts';

export type Resident = Pick<PetFace, 'seed' | 'stage' | 'outfit'> & {
  plot: number;
  name: string | null;
  decor?: 'garden' | 'music' | 'library' | 'stars' | 'kitchen' | 'studio';
  friends?: { plot: number; kind: 'best' | 'friends' | 'rivals' }[];
  owner?: Pick<Face, 'name' | 'picture' | 'look'>;
};
export type World = {
  layout: 1;
  timeline?: Period[];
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
type Tag = 'green' | 'road' | 'home' | 'garden' | 'mill' | 'fish' | 'market' | 'bakery' | 'picnic' | 'music' | 'flowers';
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
  const dockPaths: Place[] = [];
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
        // Round the back of the cottage before turning down its side.
        // Keep this bend above even the tallest windmill and its blades.
        let side = node(a.x + 47, mid.y + 4),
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
        dockPaths.push(f);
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
  for (const [x, column] of [
    [453, 2],
    [878, 4],
  ] as const) {
    const turn = node(x, 455);
    const cottage = node(x, 418, 'home');
    join(towns[1]![column]!, turn, 6);
    join(turn, cottage, 5);
    buildings.push([cottage, 1 + r(3)]);
  }
  const homes = nodes.filter((n) => n.tag === 'home');
  const distance = (n: Point) => (n.x - 670) ** 2 + (n.y - 440) ** 2;
  homes.sort((a, b) => distance(a) - distance(b) || a.i - b.i);
  // Leave plot numbering intact. Reserve a riverside green for gatherings.
  const green = node(592, 515, 'green');
  const gate = node(green.x + 37, green.y);
  join(dockPaths[1]!, gate, 5);
  join(gate, green, 5);
  for (const [i, tag] of (['garden', 'flowers', 'music', 'picnic'] as const).entries()) {
    if (!nodes.some((n) => n.tag === tag)) {
      const a = towns[i % 2 === 0 ? 0 : 2]![i < 2 ? 1 : 5]!;
      join(a, node(a.x - 45, a.y + 36, tag), 4);
    }
  }
  // Leave space for a group between the blanket and the next roof.
  for (const stop of nodes) {
    if (!['music', 'garden', 'picnic', 'flowers'].includes(stop.tag)) continue;
    for (const h of homes) {
      if (abs(stop.x - h.x) < 64 && stop.y < h.y && h.y - stop.y < 89) stop.y = h.y - 89;
    }
  }
  const cart = { x: green.x, y: green.y - 25 };
  return { homes, nodes, paths, buildings, towns, ducks, green, gate, cart };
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
  plan?: Plan;
  busy?: boolean;
  circle?: boolean;
  indoors: boolean;
  door: number;
};
// Aim at the visible body, or the actual cottage the Orien entered.
// Near a boundary, fit the viewport around the target before clamping it.
export function followFrame(p: Walker, home: boolean, height: number, vw: number, vh: number) {
  const location = home ? p.home : p.indoors ? p.n : p.pos;
  const x = location.x;
  const y = location.y - (home || p.indoors ? 30 : height / 2);
  const fit = max(vw / (2 * max(1, min(x, W - x))), vh / (2 * max(1, min(y, H - y))));
  return { x, y, fit };
}

type Trip = { end: Place; stops: Place[]; distances: number[]; length: number };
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
    if (n === home || (n.tag === 'road' && n.near.every((p) => p.tag !== 'green'))) continue;
    const stops = [n];
    for (let u = n; u !== home; ) {
      u = prev.get(u)!;
      stops.unshift(u);
    }
    destinations.push({ end: n, stops, distances: stops.map((s) => cost.get(s)!), length });
  }
  return destinations;
}

export const turnSeconds = 90;
export type Weather = 'clear' | 'wind' | 'rain' | 'storm' | 'snow' | 'fog';
export type Season = 'spring' | 'summer' | 'autumn' | 'winter';
export type Occasion = 'merchant' | 'derby' | 'visitor' | 'bonfire' | 'festival' | 'meteors';
export type Activity =
  | Exclude<Tag, 'road' | 'home' | 'green'>
  | Occasion
  | 'sleep'
  | 'shelter'
  | 'birthday'
  | 'gift'
  | 'visit'
  | 'chase';
export type Plan = { plot: number; kind: Activity; peer?: number | null; bond?: number };
export type Period = { turn: number; weather: Weather; season: Season; event: Occasion | null; plans: Plan[] };

// Used by the offline preview, and while reconnecting after missing both
// scheduled turns. Never infer another owner's relationships on the client.
export function localPeriod(turn: number, residents: Resident[]): Period {
  const part = turn % 8;
  const season = (['spring', 'summer', 'autumn', 'winter'] as const)[Math.floor(turn / 960) % 4]!;
  const event =
    part === 2
      ? (['merchant', 'derby', 'visitor'] as const)[Math.floor(turn / 8) % 3]!
      : part === 5
        ? (['bonfire', 'festival', 'meteors'] as const)[Math.floor(turn / 8) % 3]!
        : null;
  const weather = event
    ? 'clear'
    : dice(Math.imul(turn, 374761393)).pick([
        'clear',
        'wind',
        'clear',
        'rain',
        'fog',
        'storm',
        season === 'winter' ? 'snow' : 'clear',
      ] as const);
  const plans = residents.map(({ plot, seed }, i): Plan => {
    const { pick } = dice(Math.imul(plot, 883) ^ seed ^ Math.imul(turn, 374761393));
    const kind =
      part === 7 && i % 3 !== 0
        ? 'sleep'
        : weather === 'storm' && i % 4 !== 0
          ? 'shelter'
          : event && i < 6
            ? event
            : pick(['fish', 'market', 'music', 'picnic', 'garden', 'flowers', 'bakery', 'mill'] as const);
    return { plot, kind };
  });
  return { turn, season, event, weather, plans };
}

export function daylight(seconds: number) {
  // Sunrise, four daylight outings, sunset, then two night outings.
  return (1 + cos(((seconds / turnSeconds - 2.7) * Math.PI) / 4)) / 2;
}

export function journeys(map: Layout, residents: Resident[]) {
  const people: Walker[] = residents.map((resident) => {
    const home = map.homes[(resident.plot - 1) % size]!;
    return {
      resident,
      home,
      n: home,
      pos: { x: home.x, y: home.y },
      walking: false,
      returning: false,
      flip: false,
      indoors: false,
      door: 0,
    };
  });
  const byPlot = new Map(people.map((p) => [p.resident.plot, p]));
  const paths = people.map((p) => routes(p.home));
  const stage = map.green;
  const docks = map.nodes.filter((n) => n.tag === 'fish');
  function destination(plan: Plan, p: Walker, i: number, turn: number) {
    const { kind, peer } = plan;
    const plot = p.resident.plot;
    const friend = peer && byPlot.get(peer);
    const host = friend && (turn % 2 ? friend.resident.plot < plot : friend.resident.plot > plot) ? friend : p;
    if (kind === 'sleep' || kind === 'shelter' || kind === 'birthday') return p.home;
    if (kind === 'visit' || kind === 'gift') return host.home;
    if (kind === 'derby') return docks[1]!;
    if (kind === 'chase' || isOccasion(kind)) return stage;
    // Both members of a pair choose the same stop even across a river.
    const from = friend ? people.indexOf(host) : i;
    const options = paths[from]!.filter((route) => route.end.tag === kind).sort((a, b) => a.length - b.length);
    const r = dice(host.resident.seed ^ Math.imul(turn, 547)).r;
    return options[r(min(2, options.length))]?.end ?? stage;
  }
  function prepare(period: Period) {
    const plans = new Map(period.plans.map((p) => [p.plot, p]));
    const seats = new Map<number, number>();
    return people.map((p, i) => {
      const plan = plans.get(p.resident.plot) ?? { plot: p.resident.plot, kind: 'market' as const };
      // A three-way picnic links each neighbor to the next. Anchor all
      // three routes at one blanket, independent of viewer or arrival time.
      const next = plan.peer && plans.get(plan.peer);
      const third = next && next.peer && plans.get(next.peer);
      const circle =
        plan.kind === 'picnic' && next && third && third.peer === plan.plot
          ? [plan.plot, next.plot, third.plot].sort((a, b) => a - b)
          : undefined;
      const leader = circle && byPlot.get(circle[0]!);
      const n = leader
        ? destination({ plot: leader.resident.plot, kind: 'picnic' }, leader, people.indexOf(leader), period.turn)
        : destination(plan, p, i, period.turn);
      const trip = paths[i]!.find((t) => t.end === (plan.kind === 'bonfire' ? map.gate : n));
      const seat = seats.get(n.i) ?? 0;
      seats.set(n.i, seat + 1);
      const { r } = dice(Math.imul(period.turn, 487) ^ p.resident.seed);
      const start = r(9),
        end = turnSeconds - r(8);
      const duration = trip ? limit(trip.length / (14 + r(7)), 4, plan.kind === 'visit' ? 22 : 31) : 0;
      return { plan, n, trip, seat, start, end, duration, place: circle?.indexOf(plan.plot) };
    });
  }
  let current: Period | undefined, trips: ReturnType<typeof prepare>;
  return (seconds: number, period?: Period) => {
    const turn = floor(seconds / turnSeconds);
    if (!current || turn !== current.turn || (period && period !== current)) {
      current = period ?? localPeriod(turn, residents);
      trips = prepare(current);
    }
    const t = seconds - turn * turnSeconds;
    for (const [i, p] of people.entries()) {
      const { plan, n, trip, seat, start, end, duration, place } = trips![i]!;
      const { kind, peer } = plan;
      const fraction = duration ? limit(min(t - start, end - t) / duration, 0, 1) : 1;
      p.n = fraction === 0 ? p.home : n;
      p.walking = fraction > 0 && fraction < 1;
      p.returning = p.walking && t > end - duration;
      p.friend = undefined;
      p.circle = place !== undefined;
      p.flip = false;
      p.plan = plan;
      p.busy = fraction === 1;
      p.door = 0;
      p.indoors = false;
      if (trip) {
        const d = fraction * trip.length;
        let k = 1;
        while (k < trip.stops.length - 1 && trip.distances[k]! < d) k++;
        const a = trip.stops[k - 1]!,
          b = trip.stops[k]!;
        const ratio = (d - trip.distances[k - 1]!) / (trip.distances[k]! - trip.distances[k - 1]!);
        p.pos.x = a.x + (b.x - a.x) * ratio;
        p.pos.y = a.y + (b.y - a.y) * ratio;
        p.flip = p.walking && (p.returning ? b.x > a.x : b.x < a.x);
      } else {
        p.pos.x = n.x;
        p.pos.y = n.y;
      }
      if (kind === 'sleep' || kind === 'shelter' || kind === 'visit') {
        // Walk through a lit doorway. A host stays out to greet its guest.
        const enter = kind === 'visit' ? 33 : start + 2,
          leave = kind === 'visit' ? 59 : end - 3;
        const threshold = min(t - enter, leave - t);
        if (threshold > 0) {
          p.door = limit(threshold / 1.3, 0, 1);
          p.indoors = threshold > 1.3;
          p.pos.y -= p.door * 10;
        }
      }
      if (!p.busy || p.door > 0) continue;
      const spread = limit(min(t - start, end - t) - duration, 0, 2) / 2;
      if (place !== undefined) {
        p.pos.x += (place - 1) * 22 * spread;
        p.pos.y += (place === 1 ? 17 : 0) * spread;
        p.flip = place === 2;
      } else if (n === stage) {
        const angle = ((seat % 8) * Math.PI) / 4 + 0.35;
        if (kind === 'merchant') {
          // Approach from below the wheels. Nobody queues behind the counter.
          const side = seat % 2 === 0 ? -1 : 1;
          const [dx, dy] = (
            [
              [34, -6],
              [13, 12],
              [43, 22],
              [14, 38],
            ] as const
          )[floor(seat / 2) % 4]!;
          p.pos.x += side * dx * spread;
          p.pos.y += dy * spread;
        } else if (kind === 'bonfire') {
          const phase =
            ((angle > Math.PI ? angle - 2 * Math.PI : angle) * limit(min(t - start, end - t) - duration, 0, 5)) / 5;
          p.pos.x = n.x + 37 * cos(phase);
          p.pos.y = n.y + 29 * sin(phase);
        } else {
          p.pos.x += cos(angle) * 35 * spread;
          p.pos.y += (sin(angle) * 24 + 8) * spread;
        }
        p.flip = p.pos.x > n.x;
        if (kind === 'festival') p.pos.y -= abs(sin(seconds * 5 + seat)) * 4 * spread;
        if (kind === 'chase') {
          const phase = seconds * 1.6 + (peer && p.resident.plot < peer ? Math.PI : 0);
          p.pos.x = n.x + cos(phase) * 35 * spread;
          p.pos.y = n.y + sin(phase) * 19 * spread;
          p.flip = sin(phase) > 0;
        }
      } else if (kind === 'derby') {
        p.pos.x -= (seat % 4) * 23 * spread;
        p.pos.y += (floor(seat / 4) * 14 - 4) * spread;
      }
    }
    for (const p of people) {
      const q = p.plan?.peer && byPlot.get(p.plan.peer);
      if (
        q &&
        p.busy &&
        q.busy &&
        !p.door &&
        !q.door &&
        p.n === q.n &&
        q.plan?.peer === p.resident.plot &&
        p.plan?.kind !== 'chase'
      ) {
        p.friend = q;
        p.flip = p.resident.plot > q.resident.plot;
      }
    }
    separate(people);
    return people;
  };
}
export const isOccasion = (kind: Activity): kind is Occasion =>
  ['merchant', 'derby', 'visitor', 'bonfire', 'festival', 'meteors'].includes(kind);
function separate(people: Walker[]) {
  // Bound crowd avoidance to each walker's clear corridor. Repeated pushes
  // must never carry someone through a counter, off a bridge or into trees.
  const anchors = people.map((p) => ({ ...p.pos }));
  for (let pass = 0; pass < 4; pass++)
    for (let i = 0; i < people.length; i++) {
      const p = people[i]!,
        a = p.pos;
      if (p.door > 0) continue;
      for (let j = i + 1; j < people.length; j++) {
        const q = people[j]!,
          b = q.pos;
        if (q.door > 0 || abs(a.x - b.x) > 30 || abs(a.y - b.y) > 30) continue;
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
        const push = (0.5 * (space - dist)) / dist;
        a.x -= dx * push;
        b.x += dx * push;
        a.y -= dy * push;
        b.y += dy * push;
      }
      const origin = anchors[i]!;
      const waiting = !p.walking && p.n.tag !== 'green' && !p.circle;
      const radius = waiting ? 14 : 4;
      a.x = limit(a.x, origin.x - radius, origin.x + radius);
      a.y = limit(a.y, origin.y - (waiting ? 0 : 4), origin.y + (waiting ? 11 : 4));
      // Put friends beside the doorstep, below the mailbox and flower box.
      if (p.n.tag === 'home' && p.busy && p.friend) a.y = max(a.y, p.n.y + 9);
      if (p.n.tag === 'fish' && !p.walking) a.x = min(a.x, p.n.x + 4);
    }
}
