import assert from 'node:assert/strict';
import test from 'node:test';
import { followTransfer, newerBalances } from '../src/services/solanaReads.ts';
import type { TransferReceipt } from '../src/services/payments.ts';

const sol = (balance: string | null, slot?: number, at?: number) => ({ unit: 'SOL' as const, balance, slot, at });
const shown = (...args: Parameters<typeof newerBalances>) => newerBalances(...args)[0]!.balance;

test('a balance from an earlier slot never replaces a newer one', () => {
  assert.equal(shown([sol('0', 200, 1000)], [sol('0.22', 190)], 2000), '0');
  assert.equal(shown([sol('0.22', 200, 1000)], [sol('0', 210)], 2000), '0');
  assert.equal(shown([sol('0.22', 200, 1000)], [sol('0.3', 200)], 2000), '0.3');
  assert.equal(shown(undefined, [sol('0.22', 190)], 2000), '0.22');
});

test('an earlier slot is believed again after two minutes, and when a slot is unknown', () => {
  const held = newerBalances([sol('0', 9_999, 1000)], [sol('0.5', 200)], 100_000);
  assert.equal(held[0]!.balance, '0');
  assert.equal(shown(held, [sol('0.5', 210)], 121_001), '0.5', 'keeping it does not start the time again');
  assert.equal(shown([sol('0', 200, 1000)], [sol('0.5', 0)], 2000), '0.5');
  assert.equal(shown([sol('0', 200, 1000)], [sol('0.5')], 2000), '0.5');
  assert.equal(shown([sol(null, 200, 1000)], [sol('0.5', 190)], 2000), '0.5');
  assert.equal(shown([sol('0', 200, 1000)], [sol(null, 0)], 2000), null);
});

const receipt = (state: TransferReceipt['state'], signature = 'a'): TransferReceipt => ({ amount: '1', recipient: 'x', signature, state });
async function follow(answers: (TransferReceipt | null | Error)[], wanted = () => true) {
  let changes = 0, asked = 0;
  await followTransfer(receipt('pending'), async () => {
    const answer = answers[Math.min(asked++, answers.length - 1)]!;
    if (answer instanceof Error) throw answer;
    return answer;
  }, () => changes++, wanted, async () => {});
  return { changes, asked };
}

test('a sent payment is followed until it is final, through a failed check', async () => {
  assert.deepEqual(await follow([receipt('pending'), new Error('busy'), receipt('confirmed'), receipt('confirmed'), receipt('finalized')]), { changes: 2, asked: 5 });
  assert.deepEqual(await follow([receipt('failed')]), { changes: 1, asked: 1 });
});

test('following stops for another wallet, another payment, or one that never settles', async () => {
  assert.deepEqual(await follow([receipt('confirmed')], () => false), { changes: 0, asked: 0 });
  assert.deepEqual(await follow([receipt('confirmed', 'b')]), { changes: 0, asked: 1 });
  assert.deepEqual(await follow([receipt('pending')]), { changes: 0, asked: 80 });
});
