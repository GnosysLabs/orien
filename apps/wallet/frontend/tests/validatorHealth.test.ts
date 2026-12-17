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
