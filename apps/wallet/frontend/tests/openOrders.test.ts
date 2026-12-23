import test from 'node:test';
import assert from 'node:assert/strict';
import { openLines, orderLine, solText } from '../src/features/exchange/openOrders.ts';
import type { Offer, Order, SellOffer } from '../src/services/exchange.ts';
import { bookRows, offerSales } from '../src/services/market.ts';

const buy = (id: number, orn: string, sol: string, ornTotal = orn, solTotal = sol) =>
  ({ id, name: 'Me', orn, sol, ornTotal, solTotal, mine: true }) as unknown as Offer;
const sell = (id: number, orn: string, sol: string, price: string) =>
  ({ id, seller: 'Me', orn, sol, price, mine: true, offline: false, min: '0.01' }) as SellOffer;
const order = (id: string, more: Partial<Order>) =>
  ({ id, role: 'buy', stage: 'open', orn: '1,000', sol: '0.09', ornBought: null, created: 1, finished: false, ...more }) as Order;

test('an open order has the figures of its own row in the book', () => {
  // Part filled: the book lists what is left.
  const buys = [buy(7, '600', '0.0546', '1,000', '0.091')];
  const line = orderLine(order('a', { serverId: 7, sol: '0.091', ornBought: '400' }), [], buys);
  const row = bookRows(buys, []).bids[0]!;
  assert.deepEqual([line.price, line.orn, line.sol], [row.price, row.orn, row.sol]);
  assert.deepEqual([line.filled, line.total, line.row], [400, 1000, 'buy-7']);
  const offers = [sell(7, '300', '0.03', '0.0001')];
  const own = orderLine(order('b', { kind: 'offer', role: 'sell', offer: 7 }), offers, buys);
  assert.equal(own.row, 'sell-7');
  assert.ok(Math.abs(own.price - bookRows([], offerSales(offers)).asks[0]!.price) < 1e-12);
});

test('an order the book does not list goes by its own terms and points at no row', () => {
  const paying = orderLine(order('a', { stage: 'pay' }), [], []);
  assert.deepEqual([paying.orn, paying.sol, paying.row, paying.card], [1000, 0.09, undefined, undefined]);
  const settling = orderLine(order('b', { stage: 'settling', ornBought: '1,000' }), [], []);
  assert.equal(settling.orn, 1000);
  const stopped = orderLine(order('c', { stage: 'cancelled', finished: true, ornBought: '250' }), [], []);
  assert.deepEqual([stopped.orn, stopped.filled], [1000, 250]);
});

test('open orders: those under way first, then sells and buys as the book lists them', () => {
  const buys = [buy(1, '1,000', '0.09'), buy(2, '1,000', '0.099'), buy(3, '500', '0.05')];
  const offers = [sell(1, '100', '0.02', '0.0002'), sell(4, '100', '0.03', '0.0003')];
  const orders = [
    order('low', { serverId: 1, created: 9 }), order('mid', { serverId: 2, sol: '0.099' }), order('top', { serverId: 3, orn: '500', sol: '0.05' }),
    order('listed', { kind: 'offer', role: 'sell', offer: 1, orn: '100', sol: '0.02' }),
    order('old', { stage: 'pay', created: 2 }), order('new', { stage: 'settling', created: 3 }),
    order('gone', { stage: 'done', finished: true }),
  ];
  // The offer that already has its order shows once; the other shows by itself.
  assert.deepEqual(openLines(orders, offers, offers, buys).map(l => l.id), ['new', 'old', 'own-4', 'listed', 'top', 'mid', 'low']);
});

test('a sell order is in the book, and can be shared, only while its ORN are locked', () => {
  const offers = (['locking', 'open', 'returning'] as const).map((stage, i) => ({ ...sell(i + 1, '100', '0.02', '0.0002'), locked: true, stage }));
  assert.deepEqual(offerSales(offers).map(o => o.id), [2]);
  // The same with its order, and by its offer alone.
  const orders = offers.map(o => order('offer-' + o.id, { kind: 'offer', role: 'sell', offer: o.id, locked: true, stage: o.stage, orn: '100', sol: '0.02' }));
  for (const lines of [offers.map(o => openLines([], [o], offers, [])[0]!), orders.map(o => orderLine(o, offers, []))]) {
    assert.deepEqual(lines.map(l => [l.sale, l.row, !!l.card, l.orn]), [
      ['locking', undefined, false, 100], ['open', 'sell-2', true, 100], ['returning', undefined, false, 100],
    ]);
  }
  // Those on their way in or out come before those that wait.
  assert.deepEqual(openLines(orders, offers, offers, []).map(l => l.sale), ['locking', 'returning', 'open']);
  assert.deepEqual(openLines([], offers, offers, []).map(l => l.sale), ['locking', 'returning', 'open']);
});

test('SOL totals tell close orders apart', () => {
  assert.deepEqual([0.0904, 0.0996, 0.090412345, 1.836, 12.5, 0.3].map(solText), ['0.0904', '0.0996', '0.09041', '1.836', '12.5', '0.3']);
});
