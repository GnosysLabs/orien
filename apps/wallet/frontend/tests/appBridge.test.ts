import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';
import { payAddress, raysMissing } from '../src/services/appPay.ts';

// The page script every app gets, as shared.rs writes it.
const rust = readFileSync(new URL('../../src/miniapps/shared.rs', import.meta.url), 'utf8');
const template = rust.match(/r#"(\(\(\) => \{\{\n  if \(window\.orien\) return;[\s\S]*?\}\}\)\(\);)"#/)![1]!;

function open(currencies: string, answer: (question: any) => unknown = () => ({}), now = 'de') {
  const filled: Record<string, string> = { currencies, id: '"game"', name: '"Game"', saved: '', language: '"de"', draw_pet: '', pet: '' };
  const script = template.replace(/\{\{|\}\}|\{(\w+)\}/g, (all, name) => name ? filled[name]! : all[0]!);
  const asked: any[] = [];
  const window: any = { addEventListener() {}, dispatchEvent(event: { type: string }) { heard.push(event.type); } };
  const heard: string[] = [];
  const head = { append() {} };
  vm.runInNewContext(script, {
    window, document: { createElement: () => ({}), documentElement: head, head }, Event: class { type: string; constructor(type: string) { this.type = type; } }, Error, setTimeout, Promise,
    fetch: async (_: string, init: { body: string }) => {
      const question = JSON.parse(init.body);
      if (question.language) return { ok: true, json: async () => ({ language: now }) };
      asked.push(question);
      return { ok: true, json: async () => answer(question) };
    },
  });
  return { orien: window.orien, asked, window, heard };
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

test('a wallet that takes ORN and Rays pays in both, ORN unless told otherwise', async () => {
  const { orien, asked } = open('["ORN", "RAYS"]');
  assert.deepEqual(plain(orien.currencies), ['ORN', 'RAYS']);
  const to = 'a'.repeat(64);
  await orien.pay({ to, amount: '12.5', memo: 'Season pass', order: 'order-2', nonce: 'n1' });
  await orien.pay({ to, amount: '0.000000001', currency: 'orn' });
  await orien.pay({ currency: 'RAYS', amount: '25', memo: '50 gems' });
  assert.deepEqual(plain(asked), [
    { pay: { to, amount: '12.5', memo: 'Season pass', currency: 'ORN', order: 'order-2', nonce: 'n1' } },
    { pay: { to, amount: '0.000000001', memo: '', currency: 'ORN' } },
    { pay: { currency: 'RAYS', amount: '25', memo: '50 gems', order: '' } },
  ]);
  for (const change of [{ to: undefined }, { to: 'a'.repeat(63) }, { amount: 5 }, { amount: '0' }, { amount: '-1' }, { amount: '1,250' }, { amount: '0.0000000001' },
    { memo: 'x'.repeat(121) }, { order: 'a\nb' }, { nonce: '' }])
    await assert.rejects(orien.pay({ to, amount: '1', ...change }), JSON.stringify(change));
  for (const currency of ['SOL', 'USDC']) await assert.rejects(orien.pay({ to, amount: '1', currency }), /only in ORN, RAYS/);
  assert.equal(asked.length, 3);
});

test('an address is never shown without both of its ends', () => {
  const to = '4be1f02c' + 'a'.repeat(50) + '2d97b5';
  assert.equal(payAddress(to), '4be1f02c…2d97b5');
  assert.equal(raysMissing({ rays: 25, balance: 24.75 }), 1);
});

test('past payments come as a plain list', async () => {
  const { orien, asked } = open('["RAYS"]', () => ({ payments: [{ id: 'x', amount: '25' }] }));
  assert.deepEqual(plain(await orien.raysPayments()), [{ id: 'x', amount: '25' }]);
  assert.deepEqual(asked, [{ raysPayments: true }]);
});

test('an app reads the language of the wallet and hears when it changes', async () => {
  const { orien, window, heard } = open('["RAYS"]');
  assert.equal(orien.language, 'de');
  await new Promise(done => setTimeout(done));
  assert.ok(!heard.includes('orien#languagechange'));
  window.__orienLanguage('zh-TW');
  window.__orienLanguage('zh-TW');
  window.__orienLanguage(undefined);
  assert.equal(orien.language, 'zh-TW');
  assert.equal(heard.filter(type => type === 'orien#languagechange').length, 1);
  assert.throws(() => { 'use strict'; orien.language = 'fr'; });
  // A page that reloads starts from what it opened with, then asks.
  const later = open('["RAYS"]', undefined, 'fr');
  await new Promise(done => setTimeout(done));
  assert.equal(later.orien.language, 'fr');
});
