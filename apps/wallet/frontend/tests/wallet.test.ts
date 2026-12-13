import assert from 'node:assert/strict';
import { test } from 'node:test';
import { setImmediate } from 'node:timers/promises';
import { displayedAmount, matches, indexActivity } from '../src/features/activity/activity.ts';
import { formatAmount } from '../src/services/amount.ts';
import { observeWallet, type Snapshot, type WalletState } from '../src/services/wallet.ts';
import { tauriSource, type WalletBridge } from '../src/services/tauri.ts';
import { sampleSnapshot } from '../src/preview/sample.ts';

test('money stays in decimal text, including one unit and amounts beyond Number precision', () => {
  assert.equal(formatAmount('0.000000001', false), '0.000000001');
  assert.equal(formatAmount('0.000137', false), '0.00013');
  assert.equal(formatAmount('0.06', false), '0.06');
  assert.equal(formatAmount('19,000,000.999999999', true), '19,000,000.999999999');
  assert.equal(formatAmount('19,000,000.999999999', false), '19,000,000.99');
  assert.equal(formatAmount('0', false), '0.00');
});

test('rewards and fee-only orders match the 1.x ORN activity rules', () => {
  const { entries } = sampleSnapshot('Sample data');
  const rewards = entries.filter(e => matches(e, 'Rewards'));
  assert.deepEqual(rewards.map(e => e.kind), ['mining', 'fees', 'mining', 'fees']);
  assert.equal(rewards.length + entries.filter(e => matches(e, 'Payments')).length, entries.length);
  const unstake = entries.find(e => e.note === 'unstake')!;
  assert.equal(displayedAmount(unstake), '0.000001');
  assert.equal(displayedAmount({ ...unstake, note: 'commission' }), '0.000001');
  assert.equal(displayedAmount({ ...unstake, note: 'staked' }), '40');
});

test('history is read after reconciliation and discarded on account mismatch', async () => {
  const calls: string[] = [];
  const { entries, overview } = sampleSnapshot('Sample data');
  const replies = { overview_now: overview, activity: entries, wallets: [{ current: true, address: 'different' }] };
  const invoke = (async (command: keyof typeof replies) => {
    calls.push(command);
    return replies[command];
  }) as WalletBridge['core']['invoke'];
  const source = tauriSource({ core: { invoke }, event: { listen: async () => () => {} } });
  await assert.rejects(source.read(), /Account changed/);
  assert.deepEqual(calls, ['overview_now', 'activity', 'wallets']);
});

test('switching clears stale data and a late response cannot replace the new wallet', async () => {
  let switchWallet!: () => void;
  let resolveRead!: (value: Snapshot) => void;
  const states: WalletState[] = [];
  let stopped = false;
  const observer = observeWallet({
    async onSwitch(callback) { switchWallet = callback; return () => { stopped = true; }; },
    read: () => new Promise(resolve => { resolveRead = resolve; }),
  }, state => states.push(state));

  await setImmediate();
  resolveRead(sampleSnapshot('Sample data'));
  await setImmediate();
  assert.equal(states.at(-1)?.status, 'ready');
  const pending = observer.refresh();
  const late = resolveRead;
  switchWallet();
  assert.equal(states.at(-1)?.status, 'loading');
  const empty = sampleSnapshot('Empty wallet');
  resolveRead(empty);
  await setImmediate();
  late(sampleSnapshot('Incoming payment'));
  await pending;
  assert.deepEqual(states.at(-1), { status: 'ready', snapshot: empty });
  observer.dispose();
  assert.equal(stopped, true);
});

test('unmount during listener registration unsubscribes and never invokes a read', async () => {
  let stopped = false;
  let reads = 0;
  const observer = observeWallet({
    async onSwitch() { return () => { stopped = true; }; },
    async read() { reads++; return sampleSnapshot('Sample data'); },
  }, () => {});
  observer.dispose();
  await setImmediate();
  assert.equal(stopped, true);
  assert.equal(reads, 0);
});

test('a new payment keeps existing selection keys distinct, including identical rows', () => {
  const payment = sampleSnapshot('Sample data').entries[0]!;
  const before = indexActivity([payment, payment]);
  const after = indexActivity([{ ...payment, time: payment.time + 1 }, payment, payment]);
  assert.notEqual(before[0]!.key, before[1]!.key);
  assert.deepEqual(after.slice(1), before);
});
