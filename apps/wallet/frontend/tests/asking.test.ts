import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Asking } from '../src/features/messages/asking.ts';

test('a message the Market left out, or never answered, is asked for again', () => {
  let now = 1_000_000;
  const asking = new Asking(() => now);
  const keys: [string, number][] = [['a', 1], ['b', 2], ['c', 3]];
  assert(keys.every(([key]) => asking.due(key)));
  asking.sent(keys.map(([key]) => key));
  now += 60_000;
  assert(!asking.due('a'), 'still on its way');
  // null is an answer: it is in the reader's language already.
  assert.deepEqual(asking.answered(keys, { 1: 'Patience', 2: null }), [['a', 'Patience'], ['b', null]]);
  assert(!asking.due('c'));
  now += 5_000;
  assert(asking.due('c'));
  // Each failure waits longer, but never for good.
  const waits: number[] = [];
  for (let i = 0; i < 9; ++i) {
    asking.sent(['c']);
    assert.deepEqual(asking.answered([['c', 3]]), []);
    const wait = asking.wait(['a', 'c'])!;
    now += wait - 1;
    assert(!asking.due('c'));
    now += 1;
    assert(asking.due('c'));
    waits.push(wait / 1000);
  }
  assert.deepEqual(waits, [10, 20, 40, 80, 160, 300, 300, 300, 300]);
  asking.sent(['c']);
  assert.deepEqual(asking.answered([['c', 3]], { 3: 'Seats' }), [['c', 'Seats']]);
  assert.equal(asking.wait(['a', 'b', 'c']), undefined);
});
