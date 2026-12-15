import assert from 'node:assert/strict';
import { test } from 'node:test';
import { districtOf, journeys, layout, size, type Resident } from '../src/features/orienverse/world.ts';

function residents(district: number): Resident[] {
  return Array.from({ length: size }, (_, i) => ({
    plot: district * size + i + 1, name: null, stage: 'Regular', seed: 31337 + i,
  }));
}

test('each neighborhood has a reachable private cottage per plot, independent of vacant plots', () => {
  for (const district of [0, 1, 2, 33, 145]) {
    const map = layout(district);
    assert.equal(new Set(map.homes.map(h => [h.x, h.y].join())).size, 40);
    assert.ok(map.homes.every(h => h.tag === 'home'));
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

test('joining late and changing an outfit keep the same location on the shared clock', () => {
  const all = residents(0);
  const view = journeys(layout(0), all);
  const time = 1730400042;
  view(time - 300);
  view(time - 30);
  const before = view(time).map(p => ({ ...p.pos }));
  assert.notDeepEqual(before, view(time + 5).map(p => p.pos));
  const changed = all.map(p => ({ ...p, outfit: { hat: 'hat-crown' } }));
  assert.deepEqual(journeys(layout(0), changed)(time).map(p => p.pos), before);
});
