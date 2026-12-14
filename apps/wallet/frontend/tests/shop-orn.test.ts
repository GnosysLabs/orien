import assert from 'node:assert/strict';
import { test } from 'node:test';
import { matches, ornIssue, RAYS_WALLET, reviewOrder, stillCurrent } from '../src/features/community/shopPay.ts';
import type { Shop, ShopOrder } from '../src/services/community.ts';

const owner = 'aa'.repeat(32);
const shop = (fields: Partial<NonNullable<Shop['orn']>> = {}): Shop => ({
  items: [], worn: null, balance: 0, free: false, eligible: true,
  orn: { to: RAYS_WALLET ?? null, per_ray: '1', wallets: [owner], ...fields },
});
// Only what the shop reads of a wallet; the rest of it never comes up here.
type Wallet = NonNullable<Parameters<typeof ornIssue>[1]>;
const wallet = (fields: Record<string, unknown> = {}): Wallet => ({
  owner, name: 'Main wallet', balance: '1,000.5',
  state: { approval: 'device' as const, sequence: '7' },
  payments: {
    async quote(amount: string) { return { amount, fee: '0.46', total: String(Number(amount) + 0.46), problem: null }; },
    async submit() { throw 'unused'; },
  },
  ...fields,
}) as unknown as Wallet;
const order = (fields: Partial<ShopOrder> = {}): ShopOrder => ({
  id: 3, items: ['frame-eclipse', 'name-ember'], given: [], to: null, from: owner, seq: 7, pay_to: RAYS_WALLET ?? null,
  amount: '460000000000', orn: '460', status: 'waiting', paid: null, refund: null, ...fields,
});

test('ORN only ever goes to Orien Rays, from a verified wallet that has enough', () => {
  assert.equal(RAYS_WALLET, 'ba3fae1cf412288929f49018874c6c9559bf8eeaac8c1223acfc5cc8d026b8ad');
  assert.equal(ornIssue(shop(), wallet(), 460), undefined);
  assert.match(ornIssue(shop({ to: null }), wallet(), 460)!, /isn’t open/);
  assert.match(ornIssue(shop({ to: 'ee'.repeat(32) }), wallet(), 460)!, /isn’t Orien Rays/);
  assert.match(ornIssue(shop({ wallets: ['bb'.repeat(32)] }), wallet(), 460)!, /Switch to one of your verified wallets/);
  assert.match(ornIssue(shop({ wallets: [] }), wallet(), 460)!, /Verify this wallet/);
  assert.match(ornIssue(shop(), wallet(), 1200)!, /Not enough ORN/);
  assert.match(ornIssue(shop(), wallet({ state: { approval: 'unavailable', sequence: '7' } }), 1)!, /isn’t available/);
  assert.match(ornIssue(shop(), wallet({ state: { approval: 'device', sequence: '7', pending: {} } }), 1)!, /pending payment/);
  assert.match(ornIssue(shop(), undefined, 1)!, /isn’t available/);
});

test('the payment reviewed is the order, with the number this wallet pays next', async () => {
  const w = wallet();
  const paying = await reviewOrder(w, order(), 460);
  assert.deepEqual(paying.review, { to: RAYS_WALLET, amount: '460', fee: '0.46', balance: '1,000.5', sequence: '7', resume: null });
  for (const changed of [order({ seq: 8 }), order({ from: 'bb'.repeat(32) }), order({ pay_to: 'ee'.repeat(32) }), order({ orn: '461' }), order({ status: 'done' })]) {
    await assert.rejects(reviewOrder(w, changed, 460));
  }
  assert.equal(stillCurrent(w, paying), true);
  assert.equal(stillCurrent(wallet({ balance: '999' }), paying), false);
  assert.equal(stillCurrent(wallet({ state: { approval: 'device', sequence: '8' } }), paying), false);
  const receipt = { to: RAYS_WALLET!, amount: '460', fee: '0.46', reference: owner + '/7' };
  assert.equal(matches(paying, receipt), true);
  assert.equal(matches(paying, { ...receipt, reference: owner + '/8' }), false);
  assert.equal(matches(paying, { ...receipt, to: 'ee'.repeat(32) }), false);
});
