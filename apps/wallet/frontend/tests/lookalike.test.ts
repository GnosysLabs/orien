import assert from 'node:assert/strict';
import { test } from 'node:test';
import { imitated, markSuspicious, resembles, tiny, type Paid } from '../src/services/lookalike.ts';

// A real case, 2026-12-23: the payment, then a minute later the scam.
const real = '6Bwd3tNFQWStAjDmYZT6P9Z6vxM3qUtBX34WHagD5bHV';
const fake = '6Bwd6ykyGnVC2bkGrtHJpqU841e84dVhWSZyfB7F2bHV';
const other = 'SLAGy73Z6yZRg6Zep3shfiptEuZnsRCMrfPJSxMmEoR';
const paid = (counterparty: string, amount: string, time: number, direction: Paid['direction'] = 'received'): Paid =>
  ({ direction, counterparty, amount, time, kind: 'payment', note: null });
const sol = (...entries: Paid[]) => [{ unit: 'SOL', entries }];

test('the real scam address resembles the one it copies, which shares only three characters at the end', () => {
  assert(resembles(fake, real));
  assert(!resembles(real, real));
  assert(!resembles(other, real));
  assert(resembles(real.replace('Bwd', 'bWD'), real), 'another case is another Solana address');
});

test('Orien, Ethereum and Bitcoin addresses are compared by what differs between them', () => {
  const orn = 'be5b' + '7c'.repeat(28) + '258b';
  assert(resembles('be5b' + '11'.repeat(28) + '258b', orn));
  assert(!resembles('be5' + '11'.repeat(29) + '58b', orn), 'three and three is too common in 16 characters');
  const evm = '0x36F68a29a7656b2Bf991F5878Be16cF94D61c6DC';
  assert(resembles('0x36f6' + '0'.repeat(32) + 'c6dc', evm));
  assert(!resembles(evm.toLowerCase(), evm), 'the same address, written without capitals');
  assert(!resembles('bc1qv2alj0fq25njrjrn4h3dkxlqrvddv3lyc7hfgz', 'bc1qhhy07zs9cyhtm8gmdw6qfwhqyj6ejwhuvgn7fgz'), 'bc1q is on all of them');
});

test('dust from a lookalike of someone who really paid is marked, the real payments are not', () => {
  const rows = [paid(real, '0.223956', 300), paid(fake, '0.000001', 200), paid(real, '0.363897', 100), paid(other, '0.000001', 50)];
  assert.deepEqual(markSuspicious(rows, 'SOL', [], sol(...rows)).map(r => r.imitates?.address), [undefined, real, undefined, undefined]);
  // USDC dust is known by the SOL payment, and a contact by itself.
  const usdc = [paid(fake, '0.0001', 200)];
  assert.equal(markSuspicious(usdc, 'USDC', [], sol(...rows))[0]!.imitates?.address, real);
  assert.equal(markSuspicious(usdc, 'USDC', [{ address: real, name: 'SpaceFace' }], [])[0]!.imitates?.name, 'SpaceFace');
  assert.equal(markSuspicious(usdc, 'USDC', [], [])[0]!.imitates, undefined);
});

test('a saved address, a real amount and rewards are never marked', () => {
  const known = [{ address: real }];
  assert.equal(markSuspicious([paid(fake, '0.000001', 1)], 'SOL', [...known, { address: fake }], [])[0]!.imitates, undefined);
  assert.equal(markSuspicious([paid(fake, '0.5', 1)], 'SOL', known, [])[0]!.imitates, undefined);
  assert.equal(markSuspicious([{ ...paid(fake, '0.000001', 1), kind: 'fees' }], 'SOL', known, [])[0]!.imitates, undefined);
});

test('a payment of 0 that seems to come from you is next to nothing, a small one you sent is not', () => {
  assert(tiny(paid(fake, '0', 1, 'sent'), 'USDT'));
  assert(!tiny(paid(fake, '0.01', 1, 'sent'), 'USDT'));
  assert(tiny(paid(fake, '0.01', 1), 'USDT'));
  assert(!tiny(paid(fake, '1,000', 1), 'ORN'));
});

test('sending to a lookalike names the address it copies, also after someone was tricked once', () => {
  const history = sol(paid(fake, '1', 300, 'sent'), paid(real, '2', 100, 'sent'));
  assert.equal(imitated(fake, [], history)?.address, real);
  assert.equal(imitated(real, [], history), undefined, 'the first one paid is the real one');
  assert.equal(imitated(other, [{ address: real }], history), undefined);
});
