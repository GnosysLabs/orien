import assert from 'node:assert/strict';
import { test } from 'node:test';
import { setImmediate } from 'node:timers/promises';
import { describe, includesAddress, displayedAmount, filters, filtersFor, isTrade, matches, shortName, indexActivity, startOfPeriod } from '../src/features/activity/activity.ts';
import { ActivityProfiles } from '../src/features/activity/profiles.ts';
import { raiseOf, stakingGroups } from '../src/services/staking.ts';
import { sampleStakes } from '../src/preview/staking.ts';
import { samplePayments } from '../src/preview/payments.ts';
import { entryTitle, entryValidator, isExchange, loadPage, orn, searchTarget } from '../src/services/explorer.ts';
import { ExplorerNames } from '../src/features/explorer/names.ts';
import { official } from '../src/services/payments.ts';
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
  assert.equal(rewards.length + entries.filter(e => matches(e, 'Payments') || matches(e, 'Exchange')).length, entries.length);
  const unstake = entries.find(e => e.note === 'unstake')!;
  assert.equal(displayedAmount(unstake), '0.000001');
  assert.equal(displayedAmount({ ...unstake, note: 'commission' }), '0.000001');
  assert.equal(displayedAmount({ ...unstake, note: 'staked' }), '40');
});

test('activity keeps saved names and stable keys when a payment settles', () => {
  const sample = sampleSnapshot('Sample data');
  const rows = indexActivity(sample.entries, sample.contacts);
  const sent = rows.find(row => row.reference === 'sample-main-only/128')!;
  assert.equal(sent.name, 'Jules Park');
  assert.equal(indexActivity([{ ...sent, time: sent.time + 30 }])[0]?.key, sent.key);
});

test('the public staking list is ready before wallet proofs, with the owner kept separate', async () => {
  const { validators } = await sampleStakes().validators();
  const [mine, available, unavailable] = validators;
  const cards = [{ ...mine!, stakeable: false }, { ...available!, stakeable: true }, { ...unavailable!, stakeable: false }];
  assert.deepEqual(stakingGroups(undefined, mine!.account, cards), {
    accounts: [available!.account], unavailable: [unavailable!.account],
  });
});

test('staking keeps held and owned validators out of the unavailable group', async () => {
  const sample = sampleStakes();
  const now = await sample.now();
  const validators = (await sample.validators()).validators.slice(0, 4);
  const held = validators[0]!, available = validators[1]!, unavailable = validators[2]!;
  // One that is only full stays in the main list, after the ones with room.
  const full = validators[3]!;
  assert.equal(full.room, '0');
  held.stakeable = false;
  now.address = 'owner';
  validators.push({ ...unavailable, account: now.address });
  assert.deepEqual(stakingGroups(now, now.address, validators), {
    accounts: [held.account, available.account, full.account], unavailable: [unavailable.account],
  });
  unavailable.stakeable = true;
  assert.deepEqual(stakingGroups(now, now.address, validators), {
    accounts: [held.account, available.account, unavailable.account, full.account], unavailable: [],
  });
  // Full by the network's own reading, though the list still offers it.
  assert.deepEqual(stakingGroups(now, now.address, validators, account => account === available.account ? 0n : undefined).accounts,
    [held.account, unavailable.account, full.account, available.account]);
  // Full and failing another check: still unavailable.
  full.checks.find(c => c.id === 'reachable')!.ok = false;
  assert.deepEqual(stakingGroups(now, now.address, validators).unavailable, [full.account]);
});

test('a validator whose commission is about to rise stays in the main list, last, and says when', async () => {
  const dir = await sampleStakes().validators();
  const rising = dir.validators.find(v => v.raise)!;
  assert.equal(rising.stakeable, false);
  const { accounts } = stakingGroups(undefined, 'me', dir.validators);
  assert.ok(accounts.indexOf(rising.account) > accounts.indexOf(dir.validators[1]!.account));
  assert.deepEqual(raiseOf(null, rising, dir), { percent: '20', epoch: 956, hours: 144 });
  assert.equal(raiseOf(null, dir.validators[0], dir), null);
  rising.checks.find(c => c.id === 'sync' || c.id === 'reachable')!.ok = false;
  assert.ok(stakingGroups(undefined, 'me', dir.validators).unavailable.includes(rising.account));
});

test('staking uses the validator page while payments to its operator keep the personal avatar', async () => {
  const sample = sampleSnapshot('Sample data');
  const rows = indexActivity(sample.entries, sample.contacts);
  const reward = rows.find(row => row.kind === 'fees' && row.counterparty)!;
  const ownFees = rows.find(row => row.kind === 'fees' && !row.counterparty)!;
  const payment = { ...reward, kind: 'payment' as const, name: 'Operator – Main' };
  const staking = sampleStakes();
  const dir = await staking.validators();
  dir.validators[0]!.profile!.picture = 'validator.png';
  const address = reward.counterparty!;
  const payments = samplePayments([sample], () => sample, false, false);
  payments.pictures = async () => ({ [address]: { name: 'Operator', picture: 'operator.png' } });
  const profiles = new ActivityProfiles(address, {
    staking, payments, choose() {}, async balances() { return {}; },
  });

  // A saved contact is already present, and the personal lookup for a
  // payment to the same address can finish before the validator lookup.
  assert.equal(profiles.identify(reward).name, undefined);
  profiles.lookup([payment]);
  await setImmediate();
  assert.equal(profiles.identify(payment).avatar?.file, 'operator.png');
  profiles.lookup(rows);
  const pending = profiles.identify(reward);
  assert.equal(pending.name, undefined);
  assert.equal(pending.avatar, undefined);
  assert.equal(pending.counterparty, address);
  await setImmediate();
  for (const row of [reward, ownFees, ...rows.filter(r => r.note && !isTrade(r))]) {
    const display = profiles.identify(row);
    assert.equal(display.name, 'Northstar Node');
    assert.equal(display.avatar?.file, 'validator.png');
    assert.equal(display.key, row.key);
  }
  assert.equal(profiles.identify(payment).name, 'Operator – Main');
  assert.equal(profiles.identify(payment).avatar?.name, 'Operator');
  assert.equal(profiles.identify(rows.find(row => row.kind === 'mining')!).avatar, undefined);
});

test('a trade on the Exchange says what it was, never the one-off account behind it', () => {
  const row = (fields: object) => ({ direction: 'sent', kind: null, note: null, amount: '500.5', fee: null, time: 1,
    counterparty: 'ab'.repeat(32), reference: 'cd'.repeat(32) + '/7', ...fields }) as Parameters<typeof describe>[0];
  const trades = [
    [row({ note: 'sell' }), 'Sell order'], [row({ note: 'sold' }), 'Sold ORN'],
    [row({ direction: 'received', kind: 'claim' }), 'Bought ORN'],
    [row({ direction: 'received', kind: 'refund' }), 'Returned from sell order'],
    [row({ kind: 'payment', note: 'buy' }), 'Buy order'],
    [row({ direction: 'received', kind: 'payment', note: 'exchange' }), 'Received'],
  ] as const;
  const profiles = new ActivityProfiles('ef'.repeat(32));
  for (const [entry, title] of trades) {
    assert.deepEqual(describe(entry), { title, subtitle: 'Exchange' });
    assert.equal(shortName(entry), undefined);
    assert.deepEqual(filters.filter(f => matches(entry, f)), ['All', 'Exchange']);
    const shown = profiles.identify({ ...entry, name: 'Someone', key: '1' });
    assert.equal(shown.name ?? shown.avatar, undefined);
  }
  assert(filtersFor('ORN').includes('Exchange') && filtersFor('SOL').includes('Exchange') && !filtersFor('USDC').includes('Exchange'));
  assert(!matches(row({}), 'Exchange') && matches(row({}), 'Payments'));
  assert(!isTrade(row({})) && !isTrade(row({ note: 'staked' })));
  // What comes back bears its sell order's number, and is a line of its own.
  const keys = indexActivity([trades[0][0], trades[3][0]]).map(r => r.key);
  assert.notEqual(keys[0], keys[1]);
});

test('every transaction in the explorer says what it was, and staking names the validator', () => {
  const [envelope] = Object.entries(official).find(([, name]) => name === 'Orien Red Envelope')!;
  const [me, other] = ['ab'.repeat(32), 'cd'.repeat(32)];
  const said = ([kind, counterparty, note]: [Parameters<typeof entryTitle>[0]['kind'], string | null, ('sell' | 'sold')?]) =>
    [entryTitle({ kind, counterparty, note }), isExchange({ kind, note }), entryValidator({ kind, counterparty }, me)];
  assert.deepEqual(said(['mined', null]), ['Mining reward', false, null]);
  assert.deepEqual(said(['fees', other]), ['Staking reward', false, other]);
  assert.deepEqual(said(['fees', null]), ['Validator reward', false, me]);
  assert.deepEqual(said(['unstaked', other]), ['Stake returned', false, other]);
  assert.deepEqual(said(['claimed', other]), ['Bought ORN', true, null]);
  assert.deepEqual(said(['refunded', other]), ['Returned from sell order', true, null]);
  assert.deepEqual(said(['sent', other, 'sell']), ['Sell order', true, null]);
  assert.deepEqual(said(['sent', other, 'sold']), ['Sold ORN', true, null]);
  assert.deepEqual(said(['sent', other]), ['Sent', false, null]);
  assert.deepEqual(said(['sent', envelope]), ['Red envelope sent', false, null]);
  assert.deepEqual(said(['received', envelope]), ['From a red envelope', false, null]);
  const line = (fields: object) => describe({ direction: 'sent', kind: null, note: null, amount: '62', fee: null, time: 1, counterparty: null, ...fields } as Parameters<typeof describe>[0]);
  assert.deepEqual(line({}), { title: 'Sent or staked', subtitle: 'On another device' });
  assert.deepEqual(line({ note: 'staked-elsewhere' }), { title: 'Staked', subtitle: 'On another device' });
  assert.equal(line({ counterparty: other }).title, 'Sent');
});

test('contact address matching respects the currency’s case rules', () => {
  assert(includesAddress('ABC123', 'abc', 'ORN'));
  assert(includesAddress('A91kXZ7h', 'A91k', 'SOL'));
  assert(!includesAddress('A91kXZ7h', 'a91k', 'SOL'));
});

test('date filters include the current calendar day and direction applies across activity types', () => {
  const now = new Date(2026, 2, 12, 13, 5);
  assert.equal(startOfPeriod('7 days', now), new Date(2026, 2, 6).getTime() / 1000);
  assert.equal(startOfPeriod('Today', now), new Date(2026, 2, 12).getTime() / 1000);
  const { entries } = sampleSnapshot('Sample data', now);
  assert.equal(entries.filter(e => matches(e, 'Sent') && matches(e, 'Staking')).length, 2);
  assert.equal(entries.filter(e => matches(e, 'Received') && matches(e, 'Mining')).length, 2);
});

test('Explorer separates address and checkpoint queries and rejects mismatched responses', async () => {
  const address = 'ab'.repeat(32);
  assert.deepEqual(searchTarget('  #42 '), { kind: 'checkpoint', epoch: 42 });
  assert.deepEqual(searchTarget(address.toUpperCase()), { kind: 'address', address });
  assert.equal(searchTarget('/address/' + address), undefined);
  assert.equal(orn('1250998010090245001'), '1,250,998,010.090245001');
  await assert.rejects(loadPage(async () => ({ address: 'cd'.repeat(32), activity: [] }),
    { kind: 'address', address }), error => error === 'unavailable');
  await assert.rejects(loadPage(async () => ({ checkpoint: { epoch: 5 }, validators: [] }),
    { kind: 'checkpoint', epoch: 4 }), error => error === 'unavailable');
});

test('Explorer resolves names in public batches, keeps official labels and retries failed lookups', async () => {
  const [system, label] = Object.entries(official)[0]!;
  const owner = 'ab'.repeat(32);
  const animal = 'cd'.repeat(32);
  const other = 'ef'.repeat(32);
  const batches: string[][] = [];
  const names = new ExplorerNames(async query => {
    assert.equal(query.kind, 'names');
    batches.push(query.addresses);
    if (batches.length === 2) throw 'unavailable';
    return {
      profiles: { [owner]: { name: 'Alex', wallet_name: 'Main', picture: 'alex.jpg' } },
      nicknames: { [owner]: 'Old name', [animal]: 'Swift Amber Falcon', [other]: 'Unrequested' },
    };
  });
  const rest = Array.from({ length: 99 }, (_, i) => i.toString(16).padStart(64, '0'));
  names.lookup([system, owner.toUpperCase(), owner, null, animal, ...rest]);
  names.lookup([owner, animal]);
  await setImmediate();
  assert.deepEqual(batches.map(batch => batch.length), [100, 1]);
  assert.deepEqual(names.get(system), { kind: 'official', text: label });
  assert.deepEqual(names.get(owner), { kind: 'network', text: 'Alex – Main', owner: 'Alex', picture: 'alex.jpg' });
  assert.deepEqual(names.get(animal), { kind: 'nickname', text: 'Swift Amber Falcon' });
  assert.equal(names.get(other), undefined);
  names.lookup(rest);
  assert.deepEqual(batches[2], [rest[98]]);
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

import { ornText, shortAddress } from '../src/components/format.ts';
test('modal amounts are grouped and trimmed for reading', () => {
  assert.equal(ornText('4,483.489597359'), '4,483.4895');
  assert.equal(ornText('4483.500000000'), '4,483.5');
  assert.equal(ornText('12'), '12');
  assert.equal(ornText('0.000012345678'), '0.000012');
  assert.equal(ornText(null), '—');
  assert.equal(shortAddress('5e6295f0aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa356a42'), '5e6295…6a42');
});
