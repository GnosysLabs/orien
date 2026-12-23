import test from 'node:test';
import assert from 'node:assert/strict';
import { cancelLines, clock, freeAt, heldStatus, isHeld, isSelling, partLines, phaseOf, saleLines, split } from '../src/features/exchange/held.ts';
import { openLines, orderLine } from '../src/features/exchange/openOrders.ts';
import type { HeldPart, Offer, Order } from '../src/services/exchange.ts';

// Order 24 of 2026-12-23: 395.3144 of 500 ORN came, the last seller's wallet never sent.
const start = 1_798_000_000;
const part = (more: Partial<HeldPart> = {}): HeldPart =>
  ({ orn: '104.6856', sol: '0.011', since: start, sendBy: start + 1800, backAt: start + 14_400, state: 'waiting', ...more });
const order = (more: Partial<Order> = {}) =>
  ({ id: 'a', role: 'buy', kind: 'book', stage: 'settling', orn: '500', sol: '0.0525', ornBought: '395.3144', created: 1, finished: false, serverId: 24, parts: [part()], ...more }) as Order;
const labels = (lines: { label: string }[]) => lines.map(l => l.label).join(' ');

test('a held part goes from just started to slow to late', () => {
  assert.deepEqual([60, 11 * 60, 13 * 60, 1800, 14_000].map(s => phaseOf(part(), start + s)), ['new', 'new', 'slow', 'late', 'late']);
  // Without the Market's word, the seller is never said not to have sent.
  assert.equal(phaseOf(part({ state: null }), start + 14_000), 'slow');
  assert.doesNotMatch(labels(partLines(part({ state: null }), start + 14_000)), /hasn't sent/);
  assert.equal(phaseOf(part({ state: 'sent' }), start + 14_000), 'sent');
});

test('the SOL is said to come back, and when, until it is on its way', () => {
  for (const [at, state] of [[60, 'waiting'], [900, 'waiting'], [2000, 'waiting'], [60, 'dropped'], [60, 'sent'], [900, null]] as const) {
    const last = partLines(part({ state }), start + at).at(-1)!;
    assert.match(last.label, /goes back into this order by itself at about \{1\}/);
    assert.deepEqual(last.fills, [{ sol: '0.011' }, { at: start + 14_400 }]);
  }
  assert.match(partLines(part(), start + 14_401).at(-1)!.label, /going back into this order now/);
  // The ORN was sent: what became of it is still being proven, so nothing is promised.
  assert.equal(partLines(part({ state: 'sent' }), start + 14_401).length, 1);
});

test('received, waiting and listed ORN are told apart and add up', () => {
  const all = split(order());
  assert.deepEqual([all.total, all.received, all.listed], [500, 395.3144, 0]);
  assert.ok(Math.abs(all.waiting - 104.6856) < 1e-9);
  const some = split(order({ ornBought: '100' }));
  assert.ok(Math.abs(some.received + some.waiting + some.listed - 500) < 1e-9 && some.listed > 295);
});

test('an order with a part held stays open, on top, with its whole size, listed in the book or not', () => {
  const held = order(), other = order({ id: 'b', stage: 'pay', created: 9, parts: [] });
  assert.deepEqual(openLines([other, held], [], [], []).map(l => l.id), ['a', 'b']);
  assert.deepEqual([orderLine(held, [], []).orn, orderLine(held, [], []).row], [500, undefined]);
  const row = { id: 24, mine: true, orn: '295', sol: '0.03', ornTotal: '500', solTotal: '0.0525', name: null } as unknown as Offer;
  assert.equal(orderLine(held, [], [row]).row, 'buy-24');
  assert.ok(!isHeld(order({ stage: 'open' })) && !isHeld(order({ parts: [] })));
});

test('cancelling: from when, and why not now', () => {
  assert.deepEqual(freeAt(order({ parts: [part(), part({ backAt: start + 15_000 })] }), start), { at: start + 15_000, likely: false });
  assert.match(cancelLines(order(), start + 60)[0]!.label, /at the latest/);
  assert.match(cancelLines(order(), start + 2000)[0]!.label, /^You can cancel this order from/);
  assert.deepEqual(cancelLines(order(), start + 14_400), []);
  assert.equal(heldStatus(order({ parts: [part({ state: 'sent' }), part({ state: 'dropped' })] }), start), "The seller didn't finish");
});

test('a seller is told to keep the wallet open, and until when it can send', () => {
  const sale = order({ role: 'sell', stage: 'locking', orn: '104.6856', sol: '0.011' });
  assert.ok(isSelling(sale) && !isHeld(sale));
  assert.match(labels(saleLines(sale, start)), /^Keep Orien Wallet open .* the sale stops/);
  assert.doesNotMatch(labels(saleLines({ ...sale, parts: [] }, start)), /the sale stops/);
  assert.match(labels(saleLines({ ...sale, needsApproval: true }, start)), /until you approve/);
  assert.match(labels(saleLines({ ...sale, stage: 'reporting' }, start)), /locked for the buyer/);
});

test('a time is never said earlier than it is', () => {
  assert.equal(clock(Date.UTC(2026, 11, 23, 8, 6, 1) / 1000, 'en-US'), new Date(Date.UTC(2026, 11, 23, 8, 7)).toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' }));
});
