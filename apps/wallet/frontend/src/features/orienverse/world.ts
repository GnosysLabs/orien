import type { Face } from '../../services/community.ts';
import type { PetFace } from '../../services/pets.ts';

export type Resident = Pick<PetFace, 'seed' | 'stage' | 'evo' | 'outfit'> & {
  /** The house's plot, or for a housemate out walking its own key (`mateKey`). */
  plot: number;
  /** Which of its owner's houses this is, from 0. */
  house?: number;
  /** A housemate out walking: the plot of the house it lives in. */
  home?: number;
  /** A housemate out walking: its place in its house's `housemates`. */
  mate?: number;
  name: string | null;
  decor?: 'garden' | 'music' | 'library' | 'stars' | 'kitchen' | 'studio';
  friends?: { plot: number; kind: 'best' | 'friends' | 'rivals' }[];
  owner?: Pick<Face, 'name' | 'picture' | 'look'>;
  /** The other Oriens living in this house (at most 2). They walk too. */
  housemates?: Housemate[];
};
export type Housemate = Pick<PetFace, 'seed' | 'stage' | 'evo'> & { name: string | null; outfit?: PetFace['outfit'] };
export const sites = {
  fountain: { x: 73, y: 198 },
  playground: { x: 1261, y: 471 },
  observatory: { x: 68, y: 735 },
  lighthouse: { x: 625, y: 855 },
  carnival: { x: 1255, y: 202 },
} as const;
export type Project = keyof typeof sites;
export type Projects = {
  day: number;
  helped: boolean;
  retryAfter?: number; // Seconds remaining from the Market clock.
  items: { kind: Project; progress: number; goal: number; finished: number | null }[];
};
export type Chronicle = {
  homes: Record<number, { born: number; collection: Partial<Record<Activity, number>> }>;
  trails: [number, number, Activity, number | null][];
  news: { turn: number; plot: number; kind: string; peer?: number | null }[];
  projects: Projects;
};
export type World = {
  skyTicket?: string;
  village?: Chronicle;
  /** The viewer's own houses, house 0 first (any district). */
  houses?: number[];
  layout: 1;
  timeline?: Period[];
  time: number;
  district: number;
  districts: number;
  mine: number | null;
  residents: Resident[];
};
// Extra scenery beyond the walkable map lets the camera center edge plots.
export const border = 80;
export const size = 40,
  W = 1330,
  H = 920;
export const districtOf = (plot: number) => Math.floor((plot - 1) / size);
/** Which of its neighborhood's homes a plot is. */
export const homeOfPlot = (plot: number) => (plot - 1) % size;
// The desktop message bridge stringifies integers called "mine" to preserve
// exact monetary amounts. In a world response this field is a plot ID.
export type WorldResponse = Omit<World, 'mine'> & { mine: number | string | null };

export function readWorld(data: WorldResponse): World {
  const mine = typeof data.mine === 'string' && /^[1-9][0-9]*$/.test(data.mine) ? Number(data.mine) : data.mine;
  if (
    data.layout !== 1 ||
    !Number.isFinite(data.time) ||
    !Number.isSafeInteger(data.districts) ||
    data.districts < 1 ||
    data.districts > 100000 ||
    !Number.isInteger(data.district) ||
    data.district < 0 ||
    data.district >= data.districts ||
    data.residents.length > size ||
    data.residents.some((p) => !Number.isSafeInteger(p.plot) || districtOf(p.plot) !== data.district) ||
    (mine !== null &&
      (typeof mine !== 'number' || !Number.isSafeInteger(mine) || mine < 1 || districtOf(mine) >= data.districts))
  )
    throw 'unavailable';
  return { ...data, mine };
}

export type Point = { x: number; y: number };
type Tag =
  | 'green'
  | 'road'
  | 'home'
  | 'garden'
  | 'mill'
  | 'fish'
  | 'market'
  | 'bakery'
  | 'picnic'
  | 'music'
  | 'flowers';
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
    let row = X.map((x, i) =>
      node(x + (i === 3 || i === 4 ? 0 : r(17) - 8), y + ([3, 4].includes(i) ? 0 : r(29) - 14)),
    );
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
  depth: number;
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
  const fit = max(vw / (2 * (min(x, W - x) + border)), vh / (2 * (min(y, H - y) + border)));
  return { x, y, zoom: max(limit(vh / 128, 4, 5.5), fit) };
}

type Trip = { end: Place; stops: Place[]; distances: number[]; length: number };
// Sample the centerline on both sides of a walker so the passing lane
// turns gradually at bends and converges on the doorway at either end.
function along(trip: Trip, distance: number) {
  let k = 1;
  while (k < trip.stops.length - 1 && trip.distances[k]! < distance) k++;
  const a = trip.stops[k - 1]!,
    b = trip.stops[k]!;
  const ratio = (distance - trip.distances[k - 1]!) / (trip.distances[k]! - trip.distances[k - 1]!);
  return { x: a.x + (b.x - a.x) * ratio, y: a.y + (b.y - a.y) * ratio };
}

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
/** A housemate's outing: `mate` is its place in the house's `housemates`. */
export type MatePlan = { plot: number; mate: number; kind: Activity };
export type Period = {
  turn: number;
  weather: Weather;
  season: Season;
  event: Occasion | null;
  plans: Plan[];
  mates?: MatePlan[];
};

// Every Orien in a house goes out, not only the first. A housemate walks
// under a key of its own, past any plot number, and lives at its house.
export const mateKey = (plot: number, mate: number) => plot + (mate + 1) * 10_000_000;
export const homeOf = (resident: Pick<Resident, 'plot' | 'home'>) => resident.home ?? resident.plot;
/** The houses' first Oriens, then each house's housemates as walkers. */
export function walkers(residents: Resident[]): Resident[] {
  const mates = residents.flatMap((r) =>
    (r.housemates ?? []).slice(0, 2).map(
      (m, mate): Resident => ({
        plot: mateKey(r.plot, mate),
        home: r.plot,
        mate,
        house: r.house,
        name: m.name,
        seed: m.seed,
        stage: m.stage,
        evo: m.evo,
        outfit: m.outfit,
        owner: r.owner,
      }),
    ),
  );
  return mates.length ? [...residents, ...mates] : residents;
}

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
    const home = map.homes[(homeOf(resident) - 1) % size]!;
    return {
      resident,
      home,
      n: home,
      pos: { x: home.x, y: home.y },
      depth: home.y,
      walking: false,
      returning: false,
      flip: false,
      indoors: false,
      door: 0,
    };
  });
  const byPlot = new Map(people.map((p) => [p.resident.plot, p]));
  // Housemates share their house's routes.
  const routed = new Map<Place, Trip[]>();
  const paths = people.map((p) => {
    let found = routed.get(p.home);
    if (!found) routed.set(p.home, (found = routes(p.home)));
    return found;
  });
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
  function prepare(period: Pick<Period, 'turn' | 'plans' | 'mates'>) {
    const plans = new Map(period.plans.map((p) => [p.plot, p]));
    for (const { plot, mate, kind } of period.mates ?? []) {
      const key = mateKey(plot, mate);
      if (byPlot.has(key)) plans.set(key, { plot: key, kind });
    }
    const seats = new Map<number, number>();
    const outings = people.map((p, i) => {
      const plan =
        plans.get(p.resident.plot) ??
        // A Market from before housemates went out: they choose on their own.
        (p.resident.home !== undefined
          ? localPeriod(period.turn, [p.resident]).plans[0]!
          : { plot: p.resident.plot, kind: 'market' as const });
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
    return outings.map((route) => ({ ...route, count: seats.get(route.n.i)! }));
  }
  let current: Period | undefined, trips: ReturnType<typeof prepare>;
  // Replay only the route choices from the last village day. Direction
  // doesn't matter for wear, and a missing plan never contributes a trip.
  function wear(history: Chronicle['trails']) {
    const days = new Map<number, Plan[]>();
    const counts = new Map<number, number>();
    for (const [turn, plot, kind, peer] of history) {
      if (!days.has(turn)) days.set(turn, []);
      days.get(turn)!.push({ plot, kind, peer });
    }
    for (const [turn, plans] of days) {
      const active = new Set(plans.map((p) => p.plot));
      for (const { plan, trip } of prepare({ turn, plans })) {
        if (!trip || !active.has(plan.plot)) continue;
        for (let i = 1; i < trip.stops.length; i++) {
          const edge = pathKey(trip.stops[i - 1]!, trip.stops[i]!);
          counts.set(edge, (counts.get(edge) ?? 0) + 1);
        }
      }
    }
    return counts;
  }
  function sample(seconds: number, period?: Period) {
    const turn = floor(seconds / turnSeconds);
    if (!current || turn !== current.turn || (period && period !== current)) {
      current = period ?? localPeriod(turn, residents);
      trips = prepare(current);
    }
    const t = seconds - turn * turnSeconds;
    for (const [i, p] of people.entries()) {
      const { plan, n, trip, seat, count, start, end, duration, place } = trips![i]!;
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
      p.depth = 0;
      if (trip && p.walking) {
        const d = fraction * trip.length;
        const center = along(trip, d);
        const reach = min(12, d, trip.length - d);
        const before = along(trip, d - reach),
          after = along(trip, d + reach);
        const side = (p.returning ? -1 : 1) / 6;
        const dx = (after.x - before.x) * side;
        const dy = (after.y - before.y) * side;
        // Keep right, within four units of the path. The layer changes
        // before north/south walkers meet, rather than halfway through them.
        p.pos.x = center.x - dy;
        p.pos.y = center.y + dx;
        p.depth = dy * 4;
        p.flip = dx < 0;
      } else {
        p.pos.x = p.n.x;
        p.pos.y = p.n.y;
      }
      let outside = 1;
      if (kind === 'sleep' || kind === 'shelter' || kind === 'visit') {
        // Walk through a lit doorway. A host stays out to greet its guest.
        const enter = kind === 'visit' ? 33 : start + 2,
          leave = kind === 'visit' ? 59 : end - 3;
        const threshold = min(t - enter, leave - t);
        outside = limit(-threshold / 2, 0, 1);
        if (threshold > 0) {
          p.door = limit(threshold / 1.3, 0, 1);
          p.indoors = threshold > 1.3;
          p.pos.y -= p.door * 10;
        }
      }
      const elapsed = min(t - start, end - t) - duration;
      if (count > 1 && n !== stage && kind !== 'derby' && place === undefined) {
        // Reserve places for the whole outing. Start peeling off the path
        // just before arrival, and come together at the door for a visit.
        const approach = trip ? min(1, (duration * 14) / trip.length) : 0;
        const settle = min(outside, limit((elapsed + approach) / (2 + approach), 0, 1));
        const column = seat % 2;
        const paired = seat - column + 1 < count;
        const offset = paired ? (column ? 13 : -13) : 0;
        const row = floor(seat / 2) / max(1, floor((count - 1) / 2));
        p.pos.x += (n.tag === 'fish' ? offset - 10 : offset) * settle;
        p.pos.y += (n.tag === 'home' ? 9 : n.tag === 'fish' ? row * 12 - 5 : row * 11) * settle;
      }
      if (!p.busy || p.door > 0) continue;
      const spread = limit(elapsed, 0, 2) / 2;
      if (place !== undefined) {
        p.pos.x += (place - 1) * 22 * spread;
        p.pos.y += (place === 1 ? 17 : 0) * spread;
        p.flip = place === 2;
      } else if (kind === 'flowers' && !peer && current.season !== 'winter' && current.weather === 'clear') {
        p.pos.x += chaseFlutter(seconds, p.resident.plot) * spread;
        if (spread) p.flip = cos(seconds * 1.7 + p.resident.plot) < 0;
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
          // Slow to a face-off, sulk, then make up before the walk home.
          const phase =
            (t < 41 ? (t - 41) * 1.6 : max(0, t - 50) * 1.6) + (peer && p.resident.plot < peer ? Math.PI : 0);
          const pause = limit(min(t - 39, 52 - t) / 2, 0, 1);
          p.pos.x = n.x + cos(phase) * (35 - 19 * pause) * spread;
          p.pos.y = n.y + sin(phase) * 19 * spread;
          p.flip = pause === 1 ? cos(phase) > 0 : sin(phase) > 0;
        }
      } else if (kind === 'derby') {
        p.pos.x -= (seat % 4) * 23 * spread;
        p.pos.y += (floor(seat / 4) * 14 - 4) * spread;
      }
    }
    for (const p of people) {
      p.depth += p.pos.y;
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
    return people;
  }
  return Object.assign(sample, { wear });
}
export const pathKey = (a: Place, b: Place) => min(a.i, b.i) * 65536 + max(a.i, b.i);
export const chaseFlutter = (time: number, plot: number) => sin(time * 1.7 + plot) * 5;
export const isOccasion = (kind: Activity): kind is Occasion =>
  ['merchant', 'derby', 'visitor', 'bonfire', 'festival', 'meteors'].includes(kind);
