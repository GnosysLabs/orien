import assert from 'node:assert/strict';
import { test } from 'node:test';
import { progressOf } from '../src/features/settings/ai.ts';
import type { Progress } from '../src/services/ai.ts';

const parts = (...states: Progress['parts'][number]['state'][]): Pick<Progress, 'parts'> =>
  ({ parts: states.map((state, i) => ({ act: { kind: 'buy_order', orn: String(i + 1) }, state })) });

test('the progress of a list names what is being made, then what is on its way to the order book', () => {
  const going = progressOf(parts('done', 'listing', 'doing', 'waiting'));
  assert.deepEqual([going.done, going.not, going.all, going.placed, going.over, going.now?.act.orn], [1, 0, 4, false, false, '3']);
  const placed = progressOf(parts('done', 'listing', 'listing', 'not'));
  assert.deepEqual([placed.done, placed.not, placed.placed, placed.over, placed.now?.act.orn], [1, 1, true, false, '2']);
});

test('a list is over once every change is done or was not made', () => {
  const over = progressOf(parts('done', 'not'));
  assert.deepEqual([over.over, over.not, over.now], [true, 1, undefined]);
  assert.equal(progressOf(parts('waiting')).over, false);
});
