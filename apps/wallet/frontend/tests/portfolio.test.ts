import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  groupHoldings, payments, valuation, visible,
  type HistoryPage, type Holding, type Receipt,
} from '../src/services/portfolio.ts';

function asset(chain: number, unit: string, balance: string | null): Holding {
  return { chain, unit, balance, name: String(chain) };
}

test('USD totals include each network once and preserve supported fractional amounts', () => {
  const balances = [
    asset(-2, 'ORN', '1,234.50'), asset(-1, 'USDC', '2.000001'),
    asset(1, 'USDC', '3.999999'), asset(0, 'BTC', '0.00000001'),
    asset(1, 'ETH', '0.125'), asset(8453, 'ETH', '0.25'),
  ];
  const prices = { ORN: 0.5, USDC: 1, BTC: 100000, ETH: 2000 };
  const result = valuation(balances, prices);
  assert.equal(result.partial, false);
  assert.ok(Math.abs(result.total! - 1373.251) < 1e-9);
  assert.equal(balances[3]?.balance, '0.00000001');
});

test('partial pricing distinguishes unknown balances, missing prices and known zeroes', () => {
  const eth = asset(1, 'ETH', '0.000000000000000001');
  const missing = asset(0, 'BTC', null);
  const empty = asset(56, 'BNB', '0');
  const sol = asset(-1, 'SOL', '1.5');
  assert.deepEqual(valuation([missing, sol, eth], { SOL: 100, BTC: 1 }), { total: 150, partial: true });
  assert.deepEqual(valuation([missing, eth], {}), { total: null, partial: true });
  assert.deepEqual(valuation([empty, sol], { SOL: 100 }), { total: 150, partial: false });
  assert.deepEqual(valuation([empty], { BNB: 500 }), { total: 0, partial: false });
  assert.deepEqual(valuation([asset(-2, 'ORN', '275'), empty], { BNB: 500 }), { total: null, partial: true });
  assert.deepEqual(valuation([missing, empty], { BNB: 500 }), { total: null, partial: true });
  assert.deepEqual(visible([empty, eth, missing], true, [], false), [eth, missing]);
});

test('hiding a stablecoin affects only that chain and keeps the remaining networks grouped', () => {
  const rows = [asset(-2, 'ORN', '0'), asset(-1, 'SOL', '0'), asset(-1, 'USDC', '2'),
    asset(0, 'BTC', '0'), asset(1, 'ETH', '0'), asset(1, 'USDC', '4')];
  const groups = groupHoldings(visible(rows, false, ['-1/USDC'], false));
  assert.deepEqual(groups.map(g => [g.id, g.assets.map(a => a.unit)]),
    [[-2, ['ORN']], [1, ['ETH', 'USDC']], [-1, ['SOL']], [0, ['BTC']]]);
});

test('activity merges overlapping pages with settled receipts for the selected token only', () => {
  const receipt = (unit: string, status: string, hash: string): Receipt => ({
    time: 10, hash, status,
    summary: { network: 'Solana', recipient: 'recipient', fee: '', estimate: false, amount: '2', unit },
  });
  const latest = receipt('USDC', 'finalized', 'other-token');
  latest.history = [receipt('USDT', 'finalized', 'out'), receipt('USDT', 'pending', 'waiting'),
    receipt('USDT', 'failed', 'failed')];
  const incoming = { hash: 'in', time: 24, amount: '1.000001', sent: false, peer: null, fee: null, finalized: true };
  const page: HistoryPage = { entries: [incoming, { ...incoming, sent: true, hash: 'out', amount: '2', time: 20 }, incoming],
    next: null, incomplete: false, since: null, through: null };
  assert.deepEqual(payments(page, latest, 'USDT').map(p => [p.hash, p.sent, p.time, p.peer]),
    [['in', false, 24, null], ['out', true, 20, 'recipient']]);
  assert.deepEqual(payments(undefined, latest, 'USDT').map(p => p.hash), ['out']);
  assert.deepEqual(payments(undefined, latest, 'SOL'), []);
});
