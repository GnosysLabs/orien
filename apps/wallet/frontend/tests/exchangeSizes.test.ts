import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readSizes, shareAt, track } from '../src/features/exchange/sizes.ts';

test('kept sizes are read, and damaged ones left out', () => {
  assert.deepEqual(readSizes('{"side":0.31,"orders":0.5}'), { side: .31, orders: .5 });
  assert.deepEqual(readSizes('{"side":"0.3","book":0,"orders":null,"other":0.2}'), {});
  for (const text of [null, '', 'null', '[]', '7', '{']) assert.deepEqual(readSizes(text), {});
});

test('the form shows in full, also where 2.8.0 kept a size for it', () => {
  assert.deepEqual(readSizes('{"side":0.31,"ticket":0.3}'), { side: .31 });
});

test('a line stops where a panel would get too small', () => {
  assert.equal(shareAt('side', 400, 1000, 1000), .4);
  assert.equal(shareAt('side', 50, 1000, 1000), .268);
  assert.equal(shareAt('side', 900, 1000, 1000), .474);
  // The order book is measured against the whole page, and stops within its own row.
  assert.equal(shareAt('book', 300, 700, 1000), .3);
  assert.equal(shareAt('book', 600, 700, 1000), .42);
});

test('in a window too small for both, the panel keeps its least size', () => {
  assert.equal(shareAt('orders', 90, 200, 200), .61);
});

test('the browser holds a size to the same limits', () => {
  assert.equal(track('side', .4), 'clamp(268px, 40%, calc(100% - 526px))');
  assert.equal(track('book', .3), 'clamp(246px, 30cqw, calc(100% - 280px))');
});
