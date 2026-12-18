import test from 'node:test';
import assert from 'node:assert/strict';
import { checkLabel, healthRows, type Listed } from '../src/services/staking.ts';

test('a directory answer makes no promise about ordinary wallets', () => {
  assert.equal(checkLabel({id: 'reachable', ok: true, says: ''}, true), 'The directory received a reply.');
  const listed = { served: 24, agreed: 18, stakeable: true,
    miner_reports: { against: 100, reports: 300, shares: 305, out_of_reach: false, observed_at: 123 },
    public_access: { tested: 3, answered: 2, current: 1, oldest: 120 } } as Listed;
  assert.deepEqual(healthRows(listed).map(row => [row.label, row.count]), [
    ['External checks answered', '2 / 3'], ['Up-to-date replies', '1 / 2'],
    ['Miner reports of failed connections', '100 / 300'],
  ]);
  assert.equal(healthRows(listed, true).at(-1)?.count, '18 / 24');
  assert.equal(listed.stakeable, true);
});

test('missing observations are unknown and never appear as successful checks', () => {
  const older = {} as Listed;
  assert.deepEqual(healthRows(older), []);
  assert.equal(healthRows(older, true)[0]?.label, 'No recent external checks');
  const none = { ...older, public_access: {tested: 3, answered: 0, current: 0, oldest: 123} };
  assert.deepEqual(healthRows(none).map(r => r.count), ['0 / 3']);
});

test('a few failed miner connections are not a warning', () => {
  const reports = (against: number, reports: number, out_of_reach = false) =>
    ({ stakeable: true, miner_reports: { against, reports, shares: reports, out_of_reach, observed_at: 1 } }) as Listed;
  const miners = (rows: ReturnType<typeof healthRows>) => rows.filter(r => r.label === 'Miner reports of failed connections');
  // What healthy validators see: no row on the card, a plain row for the operator.
  for (const listed of [reports(44, 11_000), reports(4, 11_000), reports(549, 11_000)]) {
    assert.deepEqual(healthRows(listed), []);
    assert.deepEqual(miners(healthRows(listed, true)).map(r => r.warn), [false]);
  }
  assert.equal(miners(healthRows(reports(44, 11_000), true))[0]?.count, (44).toLocaleString() + ' / ' + (11_000).toLocaleString());
  // From 1 in 20, and always once the validators count it out of reach.
  assert.deepEqual(healthRows(reports(550, 11_000)).map(r => r.warn), [true]);
  assert.deepEqual(healthRows(reports(6_600, 11_000, true)).map(r => r.warn), [true]);
  // Too early in the hour to judge.
  assert.deepEqual(healthRows(reports(9, 40)), []);
  assert.deepEqual(healthRows(reports(4, 100)), []);
  assert.deepEqual(healthRows(reports(5, 100)).map(r => r.warn), [true]);
});
