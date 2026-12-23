import assert from 'node:assert/strict';
import { test } from 'node:test';
import { sampleSnapshot, sampleSource } from '../src/preview/sample.ts';
import { most, sampleQuote } from '../src/preview/payments.ts';
import { addressProblem, addressText, amountProblem, destinations, flagLookalikes, recents, stillCurrent,
  isSolanaAddress, suggestions, type Review } from '../src/services/payments.ts';

test('ORN validation distinguishes self, reserved, lookalike, Solana and exact saved addresses', () => {
  const snapshot = sampleSnapshot('Sample data');
  const friend = 'ab'.repeat(32);
  const own = 'cd'.repeat(32);
  snapshot.overview.address = 'ed'.repeat(32);
  snapshot.wallets = [{ address: own, name: 'Other wallet' }];
  snapshot.contacts = { [friend]: 'Alex Chen', ['1'.repeat(44)]: 'Solana', [snapshot.overview.address]: 'Me' };
  const book = destinations(snapshot);
  assert.equal(addressText('  ORIEN:' + friend.toUpperCase() + '?amount=1  '), friend);
  assert.equal(addressProblem(friend, snapshot, book), null);
  assert.equal(addressProblem(own, snapshot, book), null);
  assert.equal(addressProblem(snapshot.overview.address, snapshot, book), 'self');
  assert.equal(addressProblem('01'.repeat(32), snapshot, book), 'reserved');
  assert.equal(addressProblem('ab'.repeat(31), snapshot, book), 'invalid');
  assert.equal(addressProblem('sample-main-only', snapshot, book), 'invalid');
  assert.equal(addressProblem('abab' + '17'.repeat(28) + 'abab', snapshot, book), book.get(friend));
  assert.deepEqual(suggestions('chen', book), [book.get(friend)]);
  assert.equal(suggestions('ab', book).length, 0);
  assert.deepEqual(suggestions('abab', book), [book.get(friend)]);
  assert.equal(suggestions('solana', book).length, 0);
  assert.equal(suggestions('wallet', book)[0]?.source, 'own');
  assert.equal(suggestions('orien link', book)[0]?.source, 'official');
});

test('someone paid in SOL is known in USDC too, and so is another wallet of yours', () => {
  const snapshot = sampleSnapshot('Sample data');
  const real = '6Bwd3tNFQWStAjDmYZT6P9Z6vxM3qUtBX34WHagD5bHV';
  const fake = '6Bwd6ykyGnVC2bkGrtHJpqU841e84dVhWSZyfB7F2bHV';
  snapshot.solanaAddress = 'FoEVrwapoHbNbxLaDCGbwnbeoszu6LHB3ps1BvSZyDh1';
  snapshot.contacts = {};
  snapshot.wallets = [];
  const paid = (counterparty: string, amount: string, time: number) =>
    ({ ...snapshot.entries[0]!, direction: 'received' as const, kind: 'payment' as const, note: null, counterparty, amount, time });
  const dust = [paid(fake, '0.0001', 200)];
  snapshot.otherAssets = [{ unit: 'SOL', balance: '1', entries: [paid(real, '0.363897', 100)] }, { unit: 'USDC', balance: '1', entries: dust }];
  assert.equal(flagLookalikes(dust, snapshot, 'USDC')[0]!.imitates?.address, real);
  assert.deepEqual(addressProblem(fake, snapshot, destinations(snapshot, 'USDC'), 'USDC'), { address: real });
  assert.equal(addressProblem(real, snapshot, destinations(snapshot, 'USDC'), 'USDC'), null);
  snapshot.otherAssets = [];
  snapshot.wallets = [{ address: 'cd'.repeat(32), solanaAddress: real, name: 'SpaceFace Main' }];
  assert.equal(flagLookalikes(dust, snapshot, 'USDC')[0]!.imitates?.name, 'SpaceFace Main');
});

test('SOL and USDC share case-sensitive recipients, excluding ORN, self and unknown token accounts', () => {
  const snapshot = sampleSnapshot('Sample data');
  const recipient = '3vMe' + 'A'.repeat(36) + 'dJw7';
  const savings = '8xYX' + 'b'.repeat(36) + '9jfF';
  const owner = '4' + 'C'.repeat(43);
  const orn = 'ab'.repeat(32);
  snapshot.solanaAddress = owner;
  snapshot.contacts = { [orn]: 'Orien only', [recipient]: 'Alex Chen', [owner]: 'Main' };
  snapshot.wallets = [{ address: 'cd'.repeat(32), solanaAddress: savings, name: 'Savings' }];
  const sent = { ...snapshot.entries[0]!, direction: 'sent' as const, kind: 'payment' as const, note: null };
  snapshot.otherAssets = [
    { unit: 'USDC', balance: '20', entries: [{ ...sent, counterparty: null }] },
    { unit: 'SOL', balance: '1', entries: [{ ...sent, counterparty: recipient }] },
  ];
  for (const unit of ['SOL', 'USDC'] as const) {
    const book = destinations(snapshot, unit);
    assert.deepEqual([...book.keys()], [recipient, savings]);
    assert.equal(addressText(' solana:' + recipient + ' ', unit), recipient);
    assert.equal(addressProblem(recipient, snapshot, book, unit), null);
    assert.equal(addressProblem(owner, snapshot, book, unit), 'self');
    assert.equal(addressProblem(orn, snapshot, book, unit), 'invalid');
    assert.equal(addressProblem(recipient.replace('AA', 'Bb'), snapshot, book, unit), book.get(recipient));
    assert.equal(suggestions('cHeN', book)[0]?.address, recipient);
    assert.equal(suggestions('3vme', book).length, 0);
    assert.equal(suggestions('8xYX', book)[0]?.source, 'own');
    assert.deepEqual(recents(snapshot, book, unit, savings).map(p => p.address), [savings, recipient]);
    assert.deepEqual(recents(snapshot, book, unit, recipient).map(p => p.address), [recipient]);
  }
  assert(!isSolanaAddress('1'.repeat(44)));
  assert(!isSolanaAddress(recipient.replace('A', '0')));
  assert.equal(amountProblem('1.0000001', 'USDC'), 'precision');
  assert.equal(amountProblem('1.000001', 'USDC'), null);
  assert.equal(amountProblem('1.000000001', 'SOL'), null);
});

test('input never turns invalid text, ambiguous grouping or excess precision into another amount', () => {
  for (const value of ['1e3', '12,34', '-1', '1.2.3', '1 2', '12 ORN', '1,000,00.5', '0,5', '.']) {
    assert.equal(amountProblem(value), 'invalid', value);
  }
  assert.equal(amountProblem('0.000'), 'zero');
  assert.equal(amountProblem('0.0000000001'), 'precision');
  for (const value of ['.25', '1.', '0.000000001', '1,234.56']) assert.equal(amountProblem(value), null);
});

test('sample fees mirror the genesis floor, minimum, cap and exact spendable maximum', () => {
  assert.deepEqual(sampleQuote('0.000000001', '0.000001001'), {
    amount: '0.000000001', fee: '0.000001', total: '0.000001001', after: '0', problem: null,
  });
  assert.equal(sampleQuote('5.000000999', '6').fee, '0.005');
  assert.equal(sampleQuote('19,000,000.999999999', '20,000,000').after, '999,998.000000001');
  assert.equal(sampleQuote('5', '5').after, null);
  assert(sampleQuote('5', '5').problem);
  assert.equal(most('0.000001'), '0');
  assert.equal(most('0.000001001'), '0.000000001');
  assert.equal(most('5.005'), '5');
  assert.equal(most('100,000,000'), '99,999,999');
});

test('a pending order cannot become a new payment after a stale, mismatched or duplicate request', async () => {
  const source = sampleSource('Pending payment');
  const payments = source.controls!.payments!;
  const before = await source.read();
  const { address, balance } = before.overview;
  const { to, amount, fee, digest } = before.payment!.pending!;
  const review: Review = { to, amount, fee, resume: digest, balance, sequence: before.payment!.sequence };
  assert(!stillCurrent({ ...review, resume: null }, before));
  assert(!stillCurrent({ ...review, resume: 'another' }, before));
  assert(!stillCurrent({ ...review, to: 'ab'.repeat(32) }, before));
  const task = payments.submit(address, review);
  await assert.rejects(payments.submit(address, review));
  const receipt = await task;
  const after = await source.read();
  assert(!stillCurrent(review, after));
  assert(!stillCurrent({ ...review, resume: null }, after));
  assert.equal(after.entries.length, before.entries.length + 1);
  assert.equal(after.entries[0]?.reference, receipt.reference);
  assert.equal(after.overview.balance, '12,481.564891234');
  assert.equal(after.payment?.pending, null);
});

test('preview interruption keeps one immutable pending payment and no history until resumed', async () => {
  const source = sampleSource('Interrupted send');
  const before = await source.read();
  const payments = source.controls!.payments!;
  const { address, balance } = before.overview;
  const to = 'ab'.repeat(32);
  const review: Review = { to, amount: '5', fee: '0.005', sequence: before.payment!.sequence, balance, resume: null };
  assert.deepEqual(recents(before, destinations(before)).map(person => person.name), ['Jules Park', 'Mira Lin']);
  await assert.rejects(payments.submit(address, review));
  const pending = await source.read();
  assert.equal(pending.overview.balance, balance);
  assert.deepEqual(pending.entries, before.entries);
  assert(!stillCurrent(review, pending));
  const resume = pending.payment!.pending!.digest;
  await payments.submit(address, { ...review, resume });
  await payments.save(address, to, 'New contact');
  await assert.rejects(payments.save(address, to, 'Changed'));
  const after = await source.read();
  assert.equal(after.contacts?.[to], 'New contact');
  assert.equal(after.entries.length, before.entries.length + 1);
  assert.equal(after.overview.balance, '12,479.562891234');
  assert.equal(after.payment?.pending, null);
});
