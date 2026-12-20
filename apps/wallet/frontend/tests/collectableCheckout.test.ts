import assert from 'node:assert/strict';
import { test } from 'node:test';
import { checkout, settled } from '../src/features/collectables/pay.ts';

function memory() {
  const rows = new Map<string,string>();
  return {
    getItem: (key: string) => rows.get(key) ?? null,
    setItem: (key: string, value: string) => rows.set(key, value),
    removeItem: (key: string) => rows.delete(key),
  } as unknown as Storage;
}

const purchase = {
  from: 'a'.repeat(64), to: 'b'.repeat(64), seq: 65, units: 1_000_000_000,
  until: Math.floor(Date.now()/1000) + 900, confirmed: false,
};

test('interrupted checkout retains one payment across reopening and ignores unrelated payments', async () => {
  const storage = memory();
  checkout(1, '1', 2, storage).begin(purchase);
  const reopened = checkout(1, '1', 2, storage);
  assert.throws(() => reopened.begin({ ...purchase, seq: 66 }));
  assert.equal(checkout(2, '1', 2, storage).read(), undefined);
  assert.equal(checkout(1, '1', 9, storage).read(), undefined);
  assert.throws(() => reopened.confirm(purchase, {from: purchase.from, seq: 66}));
  const p = reopened.read()!;
  const sent = { kind: 'sent', seq: 65, counterparty: p.to, amount: String(p.units) };
  const lookup = (change: object) => settled(p, async () => ({address: p.from, activity: [{...sent, ...change}]}));
  for (const change of [{kind: 'received'}, {seq: 66}, {counterparty: p.from}, {amount: '100'}]) {
    assert.equal(await lookup(change), false);
  }
  assert.equal(await lookup({}), true);
  reopened.confirm(p, p);
  assert.equal(await settled(reopened.read()!), true);
  reopened.clear({...p, seq: 64});
  assert.ok(reopened.read());
  reopened.clear(p);
  assert.equal(reopened.read(), undefined);
});

test('cannot start a payment with an expired hold, broken storage or a corrupt journal', () => {
  const storage = memory();
  const order = checkout(1, '1', 2, storage);
  assert.throws(() => order.begin({ ...purchase, until: 1 }));
  storage.setItem = () => {};
  assert.throws(() => order.begin(purchase));
  storage.getItem = () => 'invalid';
  assert.throws(() => order.begin(purchase));
});
