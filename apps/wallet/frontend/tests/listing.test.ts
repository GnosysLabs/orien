import test from 'node:test';
import assert from 'node:assert/strict';
import { listingOf, listingText, listingTime, offerListing, Opened, settles, usual } from '../src/features/exchange/listing.ts';
import { OneRead, type Order, type SellOffer } from '../src/services/exchange.ts';

const T = 1_798_050_000;
const order = (more: Partial<Order> = {}) =>
  ({ id: 'a', role: 'buy', stage: 'open', orn: '900', sol: '0.1', ornBought: null, created: T, finished: false, fromWallet: true, needsApproval: false, problem: null, ...more }) as Order;
const said = (o: Order, listed = false, opened?: number, now = T + 10) => { const l = listingOf(o, listed, opened, now); return l && [listingText(l), listingTime(l)]; };

test('a buy order says where it is on its way to the book, and nothing once it is there', () => {
  assert.deepEqual(said(order({ stage: 'pay' })), ['Paying from your wallet', 'Usually under a minute']);
  assert.deepEqual(said(order({ stage: 'opening' })), ['Locking on Solana', 'Usually under a minute']);
  assert.deepEqual(said(order({ stage: 'registering' })), ['Going on the order book', 'Usually under a minute']);
  assert.deepEqual(said(order(), false, T + 5), ['Going on the order book', 'Usually under a minute']);
  assert.equal(said(order(), true, T + 5), undefined);
  assert.deepEqual(said(order({ stage: 'opening' }), false, undefined, T + usual + 1), ['Locking on Solana', 'Taking longer than usual']);
});

test('an open order the book does not list is on its way only for a moment, and only when it just opened', () => {
  assert.equal(said(order()), undefined);
  assert.equal(said(order(), false, T, T + settles), undefined);
  // Sellers can't fill it any more: the book leaves it out for good.
  assert.equal(said(order({ problem: 'Sellers can’t fill this order any more.' }), false, T + 5), undefined);
});

test('an order that needs the person, is being cancelled, traded or finished is not on its way', () => {
  assert.equal(said(order({ stage: 'pay', fromWallet: false })), undefined);
  assert.equal(said(order({ stage: 'pay', shortBy: '0.01' })), undefined);
  for (const stage of ['cancelling', 'settling', 'done', 'cancelled']) assert.equal(said(order({ stage }), false, T), undefined);
  // A trade over someone's offer, and a sale into a buy order, never go on the book.
  assert.equal(said(order({ kind: 'offer', stage: 'pay' })), undefined);
  assert.equal(said(order({ role: 'sell', stage: 'locking' })), undefined);
});

test('a sell order is on its way while its ORN go in', () => {
  const sell = (more: Partial<Order>) => order({ kind: 'offer', role: 'sell', locked: true, offer: 7, ...more });
  assert.deepEqual(said(sell({ stage: 'locking' })), ['Locking your ORN', 'Usually under a minute']);
  assert.equal(said(sell({ stage: 'locking', needsApproval: true })), undefined);
  assert.equal(said(sell({ stage: 'returning' })), undefined);
  assert.deepEqual(said(sell({ stage: 'open' }), false, T), ['Going on the order book', 'Usually under a minute']);
  // An older order says it by its offer; a swap under way locks for its buyer, not for the book.
  const offers = [{ id: 7, mine: true, locked: true, stage: 'locking' }] as SellOffer[];
  assert.equal(listingOf(sell({ locked: false, stage: 'open' }), false, undefined, T, offers)?.step, 'locking-orn');
  assert.equal(listingOf(sell({ locked: false, stage: 'locking' }), false, undefined, T), undefined);
  assert.equal(offerListing('locking')?.step, 'locking-orn');
  assert.equal(offerListing('open'), undefined);
});

test('an order seen to open is told once, and one found open long after is no news', () => {
  const seen = new Opened();
  assert.equal(seen.see([order({ id: 'old', created: T - 5000 }), order({ id: 'new', stage: 'registering' })], T), false);
  assert.equal(seen.see([order({ id: 'old', created: T - 5000 }), order({ id: 'new' })], T + 5), true);
  assert.equal(seen.of('new'), T + 5);
  assert.equal(seen.of('old'), undefined);
  assert.equal(seen.see([order({ id: 'new' })], T + 7), false);
  assert.equal(seen.of('new'), T + 5);
  // Open the first time it is seen, right after it was placed; and back from a trade, which is no news.
  assert.equal(seen.see([order({ id: 'new', stage: 'settling' }), order({ id: 'quick' })], T + 9), true);
  assert.equal(seen.see([order({ id: 'new' }), order({ id: 'quick' })], T + 11), false);
  assert.equal(seen.of('new'), undefined);
});

test('a read runs once at a time, and one asked for afresh begins after it', async () => {
  const ends: (() => void)[] = [];
  const read = new OneRead(() => new Promise<void>(done => ends.push(done)));
  const first = read.run();
  assert.equal(read.run(), first);
  const next = read.fresh();
  assert.equal(read.fresh(), next);
  assert.equal(ends.length, 1);
  ends[0]!(); await first;
  await new Promise(done => setTimeout(done));
  assert.equal(ends.length, 2);
  ends[1]!(); await next;
  // A failure ends it too.
  const failing = new OneRead(() => Promise.reject(new Error('no')));
  await failing.run(); await failing.run();
});
