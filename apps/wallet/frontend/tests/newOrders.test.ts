import assert from 'node:assert/strict';
import { test } from 'node:test';
import { anyNew, latestKeys, newKeys, openOrders, remember } from '../src/services/newOrders.ts';

const sell = (id: number, more = {}) => ({ id, side: 'sell', seller: 7, seller_online: true, parent: null, ...more });
const buy = (id: number, more = {}) => ({ id, side: 'buy', seller: 8, book: true, ...more });
const read = (...offers: unknown[]) => openOrders({ offers })!;
const seen = (...offers: unknown[]) => remember(new Set(), read(...offers));

test('a new sell offer or buy order is new, whatever its price', () => {
  const before = seen(sell(20), buy(3));
  assert.equal(anyNew(read(sell(20), buy(3)), before, 1), false);
  assert.equal(anyNew(read(sell(20), sell(21), buy(3)), before, 1), true);
  assert.equal(anyNew(read(sell(20), buy(3), buy(4)), before, 1), true);
  // The market numbers each side on its own.
  assert.equal(anyNew(read(buy(20)), before, 1), true);
});

test('your own order is not new', () => {
  assert.equal(anyNew(read(sell(1), buy(2, { seller: 7 })), new Set(), 7), false);
  assert.equal(anyNew(read(sell(1)), new Set(), undefined), true);
});

test('orders the Exchange leaves out wait until it shows them', () => {
  assert.equal(anyNew(read(sell(1, { seller_online: false }), buy(2, { book: false })), new Set()), false);
  assert.equal(anyNew(read(sell(1)), new Set()), true);
  // Already on the board at the last visit: its wallet opening again is not a new order.
  assert.equal(anyNew(read(sell(1)), seen(sell(1, { seller_online: false }))), false);
});

test('a bought part, and an order put back, are not new', () => {
  assert.deepEqual(read(sell(5, { parent: 4 })), []);
  const gone = remember(seen(sell(1), sell(2)), read(sell(2)));
  assert.equal(anyNew(read(sell(1), sell(2)), gone), false);
});

test('an order with a new price has a new number, and is not new', () => {
  const locked = { locked: true, created: 1_700_000_000 };
  const before = seen(sell(20, locked));
  assert.equal(anyNew(read(sell(33, locked)), before), false);
  assert.equal(anyNew(read(sell(33, { ...locked, created: 1_700_000_060 })), before), true);
  assert.equal(anyNew(read(sell(33, { ...locked, seller: 9 })), before), true);
  // Seen before this app knew about it: by its number, as it was then.
  assert.equal(anyNew(read(sell(20, locked)), new Set(['sell20'])), false);
});

test('the orders marked in the book are the ones the dot is on for', () => {
  const before = seen(sell(20), buy(3));
  const now = read(sell(20), sell(21), sell(22, { seller: 5 }), sell(23, { seller_online: false }), buy(3), buy(20));
  assert.deepEqual([...newKeys(now, before, 5)], ['sell21', 'buy20']);
  assert.equal(newKeys(read(sell(20), buy(3)), before, 5).size, 0);
});

test('a first visit marks the last day of orders, or else the latest one', () => {
  const orders = read(sell(20, { created: 500 }), sell(21, { created: 900 }), sell(22, { created: 990, seller: 5 }), sell(23, { created: 995, seller_online: false }), buy(3, { created: 950 }));
  assert.deepEqual([...latestKeys(orders, 800, 5)], ['sell21', 'buy3']);
  assert.deepEqual([...latestKeys(orders, 992, 5)], ['buy3']);
  assert.equal(latestKeys(read(sell(22, { seller: 5 })), 0, 5).size, 0);
});

test('seen orders stay few, keeping those still open', () => {
  let kept = seen(sell(1));
  for (let i = 2; i < 1500; i++) kept = remember(kept, read(sell(1), sell(i)));
  assert.equal(kept.size, 1000);
  assert.ok(kept.has('sell1') && kept.has('sell1499') && !kept.has('sell2'));
});

test('an answer that is not the order list changes nothing', () => {
  for (const page of [null, {}, { offers: 'x' }]) assert.equal(openOrders(page), null);
  assert.deepEqual(read(null, { id: 'x', side: 'sell' }, { id: 1, side: 'swap' }), []);
});
