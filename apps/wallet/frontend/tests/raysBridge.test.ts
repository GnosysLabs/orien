import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

// The page script every app gets, as shared.rs writes it.
const rust = readFileSync(new URL('../../src/miniapps/shared.rs', import.meta.url), 'utf8');
const template = rust.match(/r#"(\(\(\) => \{\{\n  if \(window\.orien\) return;[\s\S]*?\}\}\)\(\);)"#/)![1]!;

function open(currencies: string, answer: (question: any) => unknown = () => ({})) {
  const filled: Record<string, string> = { currencies, id: '"game"', name: '"Game"', saved: '' };
  const script = template.replace(/\{\{|\}\}|\{(\w+)\}/g, (all, name) => name ? filled[name]! : all[0]!);
  const asked: any[] = [];
  const window: any = { addEventListener() {}, dispatchEvent() {} };
  const head = { append() {} };
  vm.runInNewContext(script, {
    window, document: { createElement: () => ({}), documentElement: head, head }, Event: class {}, Error, setTimeout, Promise,
    fetch: async (_: string, init: { body: string }) => {
      const question = JSON.parse(init.body);
      asked.push(question);
      return { ok: true, json: async () => answer(question) };
    },
  });
  return { orien: window.orien, asked };
}
const plain = (value: unknown) => JSON.parse(JSON.stringify(value));

test('an app asks for Rays, and only for a whole number with a reason', async () => {
  const { orien, asked } = open('["RAYS"]', () => ({ currency: 'RAYS', id: 'x', amount: '25' }));
  assert.deepEqual(plain(orien.currencies), ['RAYS']);
  await orien.pay({ currency: 'RAYS', amount: 25, memo: ' 50 gems ', order: 'order-1' });
  const paid = await orien.pay({ currency: 'rays', amount: '1000', memo: 'All of it' });
  assert.equal(paid.id, 'x');
  assert.deepEqual(asked, [
    { pay: { currency: 'RAYS', amount: '25', memo: '50 gems', order: 'order-1' } },
    { pay: { currency: 'RAYS', amount: '1000', memo: 'All of it', order: '' } },
  ]);
  const good = { currency: 'RAYS', amount: 25, memo: 'Gems' };
  for (const change of [{ amount: 0 }, { amount: 1001 }, { amount: 2.5 }, { amount: -1 }, { amount: NaN }, { amount: '' }, { amount: '1e2' }, { amount: undefined },
    { memo: undefined }, { memo: '' }, { memo: ' ' }, { memo: 'a\nb' }, { memo: 'x'.repeat(121) }, { order: 'x'.repeat(121) }, { order: 7 },
    { to: 'a'.repeat(64) }, { nonce: 'n' }])
    await assert.rejects(orien.pay({ ...good, ...change }), JSON.stringify(change));
  assert.equal(asked.length, 2);
});

test('a currency this wallet does not take is refused in plain words', async () => {
  const { orien, asked } = open('["RAYS"]');
  const to = 'a'.repeat(64);
  await assert.rejects(orien.pay({ to, amount: '1' }), /can't take a payment in ORN, only in RAYS/);
  await assert.rejects(orien.pay({ to, amount: '1', currency: 'USDC' }), /USDC, only in RAYS/);
  assert.equal(asked.length, 0);
  // The wallet that pays in coins keeps its own.
  const coins = open('["ORN", "SOL", "USDC"]');
  await assert.rejects(coins.orien.pay({ currency: 'RAYS', amount: 5, memo: 'x' }), /can't take a payment in RAYS/);
  await coins.orien.pay({ to, amount: '1.5', memo: 'Tip' });
  assert.deepEqual(coins.asked, [{ pay: { to, amount: '1.5', memo: 'Tip', currency: 'ORN' } }]);
});

test('past payments come as a plain list', async () => {
  const { orien, asked } = open('["RAYS"]', () => ({ payments: [{ id: 'x', amount: '25' }] }));
  assert.deepEqual(plain(await orien.raysPayments()), [{ id: 'x', amount: '25' }]);
  assert.deepEqual(asked, [{ raysPayments: true }]);
});
