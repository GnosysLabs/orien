import assert from 'node:assert/strict';
import { test } from 'node:test';
import { cottagePlan } from '../src/features/orienverse/cottagePlan.ts';
import {
  border,
  districtOf,
  followFrame,
  H,
  journeys,
  layout,
  readWorld,
  size,
  W,
  type Resident,
} from '../src/features/orienverse/world.ts';

function residents(district: number): Resident[] {
  return Array.from({ length: size }, (_, i) => ({
    plot: district * size + i + 1,
    name: null,
    stage: 'Regular',
    seed: 31337 + i,
  }));
}

test('Find My Orien resolves the desktop bridge’s text plot ID across neighborhoods', () => {
  const response = { layout: 1, time: 30000, districts: 2, district: 0, residents: residents(0), mine: '43' } as const;
  const away = readWorld(response);
  assert.equal(away.mine, 43);
  const district = districtOf(away.mine);
  const home = readWorld({ ...response, district, residents: residents(district) });
  const people = journeys(layout(district), home.residents)(home.time / 1000);
  assert.equal(people.find((p) => p.resident.plot === home.mine)?.home, people[2]!.home);
  assert.equal(readWorld({ ...response, mine: 1 }).mine, 1);
  assert.equal(readWorld({ ...response, mine: null }).mine, null);
  for (const mine of ['0', '1.5', '43x', '81', '9007199254740993']) assert.throws(() => readWorld({ ...response, mine }));
});

test('each neighborhood has a reachable private cottage per plot, independent of vacant plots', () => {
  for (const district of [0, 1, 2, 33, 145]) {
    const map = layout(district);
    assert.equal(new Set(map.homes.map((h) => [h.x, h.y].join())).size, 40);
    assert.ok(map.homes.every((h) => h.tag === 'home'));
    const all = residents(district);
    const walkers = journeys(map, all)(1730400042);
    for (const [i, walker] of walkers.entries()) {
      assert.equal(districtOf(walker.resident.plot), district);
      assert.equal(walker.home, map.homes[i]);
      assert.ok(Number.isFinite(walker.pos.x) && Number.isFinite(walker.pos.y));
    }
    const last = journeys(map, all.slice(-1))(1730400042)[0]!;
    assert.equal(last.home, map.homes[size - 1]);
  }
});

test('every plot gets a distinct floor plan even when all neighbors share a seed', () => {
  for (const district of [0, 1, 33, 145]) {
    const plans = new Set<string>();
    for (const resident of residents(district)) {
      const original = { ...resident, seed: 42 };
      const changed = { ...original, name: 'Moss', friends: [{ plot: 2, kind: 'best' }], outfit: { hat: 'hat-crown' } };
      const plan = cottagePlan(original);
      assert.deepEqual(cottagePlan(changed), plan);
      plans.add(plan.bays.map((b) => b.area + (b.area === 'bedroom' ? b.width : '')).join());
    }
    assert.equal(plans.size, size);
  }
});

test('furniture and both visitors fit in their rooms across cottage layouts', () => {
  for (const district of [0, 1, 2, 33, 145]) {
    for (const resident of residents(district)) {
      const { bays, bed, rug, seats, bench } = cottagePlan(resident);
      assert.deepEqual(bays.map((b) => b.wall).sort(), ['gallery', 'hearth', 'window']);
      const bedroom = bays.find((b) => b.area === 'bedroom')!;
      const lounge = bays.find((b) => b.area === 'lounge')!;
      const workshop = bays.find((b) => b.area === 'workshop')!;
      assert.ok(Math.abs(bed.x - bedroom.center) + 36 <= bedroom.width / 2);
      assert.ok(Math.abs(bed.lampX - bedroom.center) + 12 <= bedroom.width / 2);
      assert.ok(bed.y - 50 >= bedroom.floor - 6 && bed.y + 5 < bedroom.bottom);
      assert.ok(Math.abs(rug.x - lounge.center) + rug.radius < lounge.width / 2);
      assert.ok(rug.y - 28 > lounge.floor + 8 && rug.y + 28 < lounge.bottom - 5);
      for (const seat of seats) {
        assert.ok(Math.abs(seat.x - lounge.center) + 24 <= lounge.width / 2);
        assert.ok(seat.y > lounge.floor && seat.y < lounge.bottom);
      }
      const plant = bench.x + (bench.x < workshop.center ? 34 : -34);
      assert.ok(Math.abs(plant - workshop.center) + 10 <= workshop.width / 2);
      assert.ok(Math.abs(bench.x - workshop.center) + 26 < workshop.width / 2);
      assert.ok(bench.y - 48 > workshop.floor + 8 && bench.y < workshop.bottom - 5);
    }
  }
});

test('joining late and changing an outfit keep the same location on the shared clock', () => {
  const all = residents(0);
  const view = journeys(layout(0), all);
  const time = 1730400042;
  view(time - 300);
  view(time - 30);
  const before = view(time).map((p) => ({ ...p.pos }));
  assert.notDeepEqual(
    before,
    view(time + 5).map((p) => p.pos),
  );
  const changed = all.map((p) => ({ ...p, outfit: { hat: 'hat-crown' } }));
  assert.deepEqual(
    journeys(layout(0), changed)(time).map((p) => p.pos),
    before,
  );
});

test('neighbors visit the same cottage, go inside together and return to separate homes', () => {
  const all = residents(0).slice(0, 2);
  const sample = journeys(layout(0), all);
  const visit = {
    turn: 3,
    weather: 'clear',
    season: 'spring',
    event: null,
    plans: all.map(({ plot }) => ({ plot, peer: 3 - plot, kind: 'visit' as const, bond: 3 })),
  } as const;
  const at = (seconds: number) => sample(270 + seconds, visit);
  const guests = at(32);
  assert.equal(guests[0]!.friend, guests[1]);
  assert.equal(guests[1]!.n, guests[0]!.home);
  assert.ok(at(45).every((p) => p.indoors));
  assert.ok(at(59).every((p) => !p.indoors));
  assert.ok(at(89.99).every((p) => p.n === p.home));
  const sleep = { ...visit, turn: 4, plans: all.map(({ plot }) => ({ plot, kind: 'sleep' as const })) };
  assert.ok(sample(404, sleep).every((p) => p.indoors && p.n === p.home && !p.friend));
});

test('a late viewer sees the same event and moving participants as a viewer already there', () => {
  const all = residents(0).slice(0, 8);
  const period = {
    turn: 5,
    weather: 'wind',
    season: 'autumn',
    event: 'festival',
    plans: all.map(({ plot }) => ({ plot, kind: 'festival' as const })),
  } as const;
  const view = journeys(layout(0), all);
  view(440);
  view(455, period);
  const inPerson = view(495, period);
  assert.ok(inPerson.every((p) => p.n.tag === 'green' && p.busy));
  assert.deepEqual(
    inPerson.map((p) => p.pos),
    journeys(layout(0), all)(495, period).map((p) => p.pos),
  );
});

test('follow keeps the body or occupied cottage centered even on the outermost plots', () => {
  const all = residents(0);
  const sample = journeys(layout(0), all);
  const turn = 7;
  for (const kind of ['sleep', 'festival'] as const) {
    const plans = all.map(({ plot }) => ({ plot, kind }));
    const people = sample(90 * turn + 14, { turn, season: 'spring', weather: 'clear', event: null, plans });
    for (const p of people) {
      const { x, y, zoom } = followFrame(p, false, 24, 1920, 1080);
      assert.equal(x, p.indoors ? p.n.x : p.pos.x);
      assert.equal(y, p.indoors ? p.n.y - 30 : p.pos.y - 12);
      assert.equal(zoom, 5.5);
      assert.ok((Math.min(x, W - x) + border) * zoom >= 960 - 1e-6);
      assert.ok((Math.min(y, H - y) + border) * zoom >= 540 - 1e-6);
    }
  }
});

test('close passes, arrivals and visits never move a neighbor abruptly', () => {
  const all = residents(0);
  const sample = journeys(layout(0), all);
  const period = {
    turn: 3,
    season: 'spring',
    weather: 'rain',
    event: null,
    plans: all.map(({ plot }, i) =>
      i < 2
        ? { plot, kind: 'visit' as const, peer: 3 - plot }
        : { plot, kind: (['market', 'bakery', 'mill', 'fish', 'garden', 'flowers'] as const)[i % 6]! },
    ),
  } as const;
  const previous = sample(270, period).map((p) => ({ ...p.pos }));
  for (let frame = 1; frame < 90 * 25; frame++) {
    for (const [i, p] of sample(270 + frame / 25, period).entries()) {
      const last = previous[i]!;
      const step = Math.hypot(p.pos.x - last.x, p.pos.y - last.y);
      assert.ok(step < 3, `plot ${p.resident.plot} jumped ${step} units at frame ${frame}`);
      Object.assign(last, p.pos);
    }
  }
});

test('a crowd approaches the merchant and fire without walking through either', () => {
  const map = layout(0),
    all = residents(0).slice(0, 8);
  const sample = journeys(map, all);
  for (const event of ['merchant', 'bonfire'] as const) {
    const period = {
      turn: 2,
      weather: 'clear',
      season: 'autumn',
      event,
      plans: all.map(({ plot }) => ({ plot, kind: event })),
    } as const;
    for (let t = 0; t < 90; t += 0.15) {
      for (const { pos } of sample(180 + t, period)) {
        if (event === 'merchant')
          assert.ok(Math.abs(pos.x - map.cart.x) > 25 || pos.y > map.cart.y + 12 || pos.y < map.cart.y - 30);
        else assert.ok(Math.hypot(pos.x - map.green.x, pos.y - map.green.y) > 19);
      }
    }
  }
});

test('a three-way outing shares one picnic spot regardless of the order of residents', () => {
  const all = residents(0).slice(0, 3).reverse();
  const period = {
    turn: 1,
    weather: 'clear',
    season: 'spring',
    event: null,
    plans: all.map(({ plot }) => ({ plot, peer: (plot % 3) + 1, kind: 'picnic' as const })),
  } as const;
  const picnic = journeys(layout(0), all)(135, period);
  assert.ok(picnic.every((p) => p.circle && p.n === picnic[0]!.n && p.n.tag === 'picnic'));
});

test('roads bend around buildings and market stands while door paths stay accessible', () => {
  for (const district of [0, 1, 2, 4, 35, 84]) {
    const map = layout(district);
    for (const [a, b] of map.paths)
      for (const [building, type] of map.buildings) {
        if (a === building || b === building) continue;
        const halfWidth = type === 5 ? 23 : 35;
        const height = type === 5 ? 37 : type === 4 ? 83 : 63;
        if (Math.max(a.y, b.y) < building.y - height || Math.min(a.y, b.y) > building.y) continue;
        for (let i = 0; i <= 32; i++) {
          const x = a.x + ((b.x - a.x) * i) / 32,
            y = a.y + ((b.y - a.y) * i) / 32;
          assert.ok(Math.abs(x - building.x) >= halfWidth || y <= building.y - height || y >= building.y - 4);
        }
      }
  }
});

test('path wear counts only recorded routes and keeps the live walkers in place', () => {
  const map = layout(0);
  const walk = journeys(map, residents(0));
  const now = walk(452);
  const before = now.map((p) => ({ ...p.pos }));
  const one = walk.wear([[1, 1, 'bakery', null]]);
  const twice = walk.wear([
    [1, 1, 'bakery', null],
    [2, 1, 'bakery', null],
  ]);
  assert.ok(one.size > 0);
  assert.equal(one.size, twice.size);
  for (const [key, n] of one) assert.equal(twice.get(key), 2 * n);
  assert.equal(walk.wear([]).size, 0);
  assert.deepEqual(
    now.map((p) => p.pos),
    before,
  );
});
