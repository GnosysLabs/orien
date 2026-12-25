import test from 'node:test';
import assert from 'node:assert/strict';
import { estimate, holdings, payouts, stakeLines, stakingPool, sums, topStakes, type Pool } from '../src/services/earnings.ts';
import type { CheckpointInfo, Overview } from '../src/services/explorer.ts';
import type { Listed } from '../src/services/staking.ts';

// Orien as it was at checkpoint 936 (2026-12-23), and what it paid.
const hornets = '5e6295f0', unicorns = '472b342c', third = 'a2f60a25', late = 'f89f7ce9';
const listed = [
  [hornets, '20000000000000', '330545083129914', '20'], [unicorns, '10000000000000', '116275483382550', '20'],
  [third, '90000000000000', '0', '50'], [late, '73600000000000', '0', '10'],
].map(([account, own_stake, staked_behind, commission_percent]) => ({ account, own_stake, staked_behind, commission_percent })) as Listed[];
const seat = (stake: string, account: string | null = null, more = {}) => ({ stake, account, ...more });
const overview = {
  epoch: 937, supply: { per_hour: '1942145449101' },
  validators: [...Array(4).fill(seat('589894858371884')), seat('350545083129914', hornets), seat('126275483382550', unicorns),
    seat('90000000000000', third), seat('1', late, { staked: '73600000000000', suspended: true })],
} as unknown as Overview;
const last = { checkpoint: { released: '1942145449101' }, rewards: { known: true, fees: '486064575141' } } as unknown as CheckpointInfo;
const none = { behind: [], own: '0', returning: [], earned: '0' };
const close = (a: number, b: number, part = 1e-6) => assert.ok(Math.abs(a - b) <= Math.abs(b) * part, `${a} is not ${b}`);

test('it works out what a real checkpoint paid', () => {
  const pool = stakingPool(overview, listed, last)!;
  const pay = payouts(pool);
  // Operators: their own stake, and 20% of what those behind them earned.
  close(pay.get(hornets)!.own + pay.get(hornets)!.commission, 73.840903206);
  close(pay.get(unicorns)!.own + pay.get(unicorns)!.commission, 28.517180558);
  close(pay.get(third)!.own, 77.177530867);
  assert.equal(pay.get(late)!.own, 0);
  // Two wallets behind them: 60,100 and 10,000 ORN, and 35,800 ORN.
  close(pay.get(hornets)!.each * 60_100, 41.229952045, 1e-3);
  close(pay.get(unicorns)!.each * 10_000, 6.860224965, 1e-3);
  close(pay.get(hornets)!.each * 35_800, 24.559605378, 1e-3);
  // Everything adds up to what the hour paid.
  const all = pool.members.reduce((sum, m) => { const p = pay.get(m.account)!; return sum + p.own + p.commission + p.each * m.behind; }, 0);
  close(all, 486.064575141);
});

test('without a recent checkpoint it goes by a quarter of new ORN', () => {
  close(stakingPool(overview, listed)!.hourly, 1942.145449101 / 4);
  const quiet = { ...last, rewards: { known: true, fees: '0' } } as unknown as CheckpointInfo;
  close(stakingPool(overview, listed, quiet)!.hourly, 1942.145449101 / 4);
  assert.equal(stakingPool({ ...overview, supply: null }, listed), null);
});

test('new ORN thin out the pay, and more so past an eighth of the vote', () => {
  const pool = stakingPool(overview, listed, last)!;
  const small = estimate(pool, unicorns, 1)!.hourly;
  const large = estimate(pool, unicorns, 50_000)!.hourly / 50_000;
  assert.ok(large < small);
  // 50,000 more behind the smaller one: its part of 616,820 staked in the vote.
  close(large, 486.064575141 / 616_820.566512464 * .8);
  assert.equal(estimate(pool, unicorns, 50_000)!.full, false);
  // The largest has room for about 15,000 before an eighth of the vote.
  assert.equal(estimate(pool, hornets, 14_000)!.full, false);
  assert.equal(estimate(pool, hornets, 40_000)!.full, true);
  assert.ok(estimate(pool, hornets, 40_000)!.hourly < estimate(pool, unicorns, 40_000)!.hourly);
  assert.equal(estimate(pool, 'nobody', 10), null);
});

test('ORN past twenty times the operator’s own stake add nothing', () => {
  const pool: Pool = { hourly: 100, seats: [{ out: false }], members: [
    { account: 'a', own: 100, behind: 1_900, keeps: 0, out: false }, { account: 'b', own: 2_100, behind: 0, keeps: 0, out: false }] };
  const at = estimate(pool, 'a', 100)!, past = estimate(pool, 'a', 2_100)!;
  assert.deepEqual([at.full, past.full], [false, true]);
  close(at.hourly, 50 * 100 / 2_100);
  close(past.hourly, 50 * (2_000 / 2_100) * (2_100 / 4_000));
});

test('every wallet’s stakes count once, an operator’s with its commission', () => {
  const pool = stakingPool(overview, listed, last)!;
  const rows = holdings(pool, listed, [hornets, 'mine', 'mine', 'unread', 'none'], {
    [hornets]: { ...none, behind: [{ validator: unicorns, units: '13000000000000' }] },
    mine: { ...none, behind: [{ validator: hornets, units: '1000000000000' }, { validator: late, units: '5000000000' }] }, unread: null,
  });
  assert.deepEqual(rows.map(r => [r.wallet, r.kind]), [
    [hornets, 'commission'], [hornets, 'own'], [hornets, 'behind'], ['mine', 'behind'], ['mine', 'behind']]);
  close(rows[0]!.hourly + rows[1]!.hourly, 73.840903206);
  assert.equal(rows.at(-1)!.hourly, 0);
});

test('the totals add up every wallet once, own stake included, and leave out what could not be read', () => {
  const positions = {
    operator: { ...none, own: '20000000000000', behind: [{ validator: unicorns, units: '500000000' }], earned: '7000000000' },
    saver: { behind: [{ validator: hornets, units: '1000000000000' }], own: '0', earned: null,
      returning: [{ validator: hornets, units: '250000000000', hours: 30 }, { validator: unicorns, units: '1', hours: 90 }] },
    unread: null,
  };
  assert.deepEqual(sums(['operator', 'saver', 'saver', 'unread', 'unknown'], positions),
    { staked: 21_000_500_000_000n, coming: 250_000_000_001n, earned: 7_000_000_000n });
  assert.deepEqual(sums([], positions), { staked: 0n, coming: 0n, earned: 0n });
});

test('a long list of stakes shows the 3 biggest and your own validator', () => {
  const behind = (...units: number[]) => units.map((u, i) => ({ validator: 'v' + i, units: String(u) }));
  const wallets = [
    { address: 'a', held: { ...none, behind: behind(5, 90, 20), returning: [{ validator: 'v0', units: '7', hours: 160 }] } },
    { address: 'b', held: { ...none, own: '10', behind: behind(40), returning: [{ validator: 'v1', units: '3', hours: 30 }] } },
  ];
  const { stakes, returning } = stakeLines(wallets);
  assert.deepEqual(stakes.map(s => Number(s.units)), [90, 40, 20, 10, 5]);
  assert.deepEqual(topStakes(stakes).map(s => Number(s.units)), [90, 40, 20, 10]);
  assert.deepEqual(returning.map(r => r.hours), [30, 160]);
  // Four all show, whatever is coming back.
  assert.equal(topStakes(stakes.slice(0, 4)).length, 4);
  assert.equal(topStakes(stakes.map(s => ({ ...s, own: false }))).length, 3);
});
