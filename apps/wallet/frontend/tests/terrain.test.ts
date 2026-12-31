import assert from 'node:assert/strict';
import { test } from 'node:test';
import { journeys, layout, pathKey, walkers, type Resident, type World } from '../src/features/orienverse/world.ts';

// A canvas that remembers only a sum of all that was drawn on it, in order.
let drawn = 0;
const sums = new WeakMap<object, { sum: number }>();
(globalThis as any).document = { createElement() {
  const canvas = { width: 0, height: 0 }, state = { sum: 7 };
  sums.set(canvas, state);
  ++drawn;
  const add = (...values: number[]) => { for (const v of values) state.sum = (Math.imul(state.sum, 31) + Math.round(v * 1000)) | 0; };
  let colour = '', code = 0;
  return Object.assign(canvas, { getContext: () => ({
    canvas, save() { add(1); }, restore() { add(2); }, translate: add, scale: add, fillRect: (x: number, y: number, w: number, h: number) => add(code, x, y, w, h),
    set fillStyle(c: string) { if (c !== colour) { colour = c; code = [...c].reduce((sum, l) => (sum * 31 + l.charCodeAt(0)) | 0, 0); } },
  }) });
} };
const { landscape } = await import('../src/features/orienverse/landscape.ts');
const { leave, take, terrain } = await import('../src/features/orienverse/terrain.ts');

const map = layout(0);
const residents: Resident[] = [1, 2, 9].map(plot => ({ plot, name: null, stage: 'Regular', seed: 31337 + plot }));
const village = (born: number) => ({ homes: { 1: { born, collection: {} }, 2: { born: born + 30, collection: {} } }, trails: [] }) as unknown as World['village'];
const world = { layout: 1, time: 0, district: 0, districts: 1, mine: 1, residents, village: village(1000) } as World;
const path = pathKey(map.paths[0]![0], map.paths[0]![1]);
function atOnce(world: World, wear: Map<number, number>, turn: number) {
  const job = landscape(map, world, 'spring', wear, turn, 2);
  for (;;) { const step = job.next(); if (step.done) return sums.get(step.value.land)!.sum; }
}
const sum = (made: Awaited<ReturnType<typeof terrain>>) => sums.get(made!.land.land)!.sum;

test('the map drawn in slices is the map drawn at once, and is drawn again only when it would differ', async () => {
  assert.ok(journeys(map, walkers(residents)));
  const ask = (world: World, wear: number, turn: number, alive = () => true) =>
    terrain(map, world, 'spring', new Map([[path, wear]]), turn, 2, alive, true);
  // Homes half grown: every turn changes the young trees.
  const first = take((await ask(world, 4, 1035))!);
  assert.equal(sum(first), atOnce(world, new Map([[path, 4]]), 1035));
  const next = take((await ask(world, 4, 1036))!);
  assert.notEqual(next, first);
  assert.notEqual(first.land.land.width, 0, 'the old one is whole while it is shown');
  leave(first);
  assert.equal(first.land.land.width, 0);

  // Grown: later turns, and a few more walks on a path, look the same, and nothing is drawn.
  const grown = take((await ask(world, 4, 1100))!);
  leave(next);
  const count = drawn;
  assert.equal(await ask(world, 8, 5000), grown);
  assert.equal(drawn, count);
  assert.equal(atOnce(world, new Map([[path, 8]]), 5000), sum(grown));
  const worn = take((await ask(world, 9, 5000))!);
  assert.notEqual(sum(worn), sum(grown));
  leave(grown);

  // Kept after the page is left, until it is asked for with something else in it.
  leave(worn);
  assert.equal(await ask(world, 9, 5001), worn);
  let slices = 0;
  assert.equal(await ask({ ...world, residents: residents.slice(1) }, 9, 5001, () => ++slices < 3), undefined, 'given up halfway');
  assert.equal(worn.land.land.width, 0);
});
