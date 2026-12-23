import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  groupHoldings, payments, valuation, visible, checkPayee, linkedRecipients, usernameTerm, networkTabs,
  loadNetworkBalances, type Balances, type HistoryPage, type Holding, type Receipt,
} from '../src/services/portfolio.ts';

function asset(chain: number, unit: string, balance: string | null): Holding {
  return { chain, unit, balance, name: String(chain) };
}

const settle = () => new Promise<void>(resolve => setImmediate(resolve));

test('a failed network read and a partial reply recover without dropping zero balances', async t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const seen: Balances[] = [];
  const requests: unknown[] = [];
  const load = loadNetworkBalances({
    async request<T>(owner: string, request: unknown) {
      requests.push([owner, request]);
      if (requests.length === 1) throw Error('offline');
      return (requests.length === 2 ? { ETH: null, USDC: '0' } : { ETH: '0.03', USDC: null }) as T;
    },
  }, 'owner', 1, ['ETH', 'USDC'], values => seen.push(values), new AbortController().signal);
  await settle();
  t.mock.timers.tick(800);
  await settle();
  assert.deepEqual(seen, [{ USDC: '0' }]);
  t.mock.timers.tick(2500);
  await load;
  assert.deepEqual(seen[1], { USDC: '0', ETH: '0.03' });
  assert.deepEqual(requests, Array(3).fill(['owner', { kind: 'balances', chain: 1 }]));
});

test('leaving a network cancels retries and a stalled read cannot publish after timeout', async t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const screen = new AbortController();
  let calls = 0;
  const load = loadNetworkBalances({
    async request() { calls++; throw Error('offline'); },
  }, 'owner', 0, ['BTC'], () => assert.fail(), screen.signal);
  await settle();
  screen.abort();
  await load;
  t.mock.timers.tick(5000);
  assert.equal(calls, 1);

  let finish!: (value: string) => void;
  const late = new Promise<string>(resolve => { finish = resolve; });
  const reports: Balances[] = [];
  const stalled = loadNetworkBalances({
    request<T>() { return late as Promise<T>; },
  }, 'owner', -1, ['USDT'], values => reports.push(values), new AbortController().signal);
  t.mock.timers.tick(20_000);
  await stalled;
  finish('2');
  await settle();
  assert.deepEqual(reports, []);
});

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

test('ORN locked in sell orders count in what the wallet is worth', () => {
  const orn = asset(-2, 'ORN', '100');
  assert.deepEqual(valuation([{ ...orn, inOrders: '1,500' }], { ORN: 0.5 }), { total: 800, partial: false });
  assert.deepEqual(valuation([orn], { ORN: 0.5 }), { total: 50, partial: false });
  // Everything can be in orders; an unread balance stays unknown.
  assert.deepEqual(valuation([{ ...orn, balance: '0', inOrders: '10' }], { ORN: 0.5 }), { total: 5, partial: false });
  assert.deepEqual(valuation([{ ...orn, balance: null, inOrders: '10' }], { ORN: 0.5 }), { total: null, partial: true });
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

const linked = {
  address: 'a'.repeat(64), name: 'Savings', bitcoin: 'bc1q' + 'p'.repeat(38),
  evm: '0x' + 'aB'.repeat(20), solana_devnet: '1'.repeat(32),
};
const maya = { id: 42, name: 'Maya', wallets: [linked] };

test('username payments use the selected network, including stablecoins, with no address fallback', () => {
  assert.equal(usernameTerm(' @MaYa '), 'maya');
  for (const address of [linked.address, linked.bitcoin, linked.evm, linked.solana_devnet]) {
    assert.equal(usernameTerm(address), '');
  }
  for (const {id, unit} of networkTabs) {
    const row = asset(id, unit, '1');
    const expected = id === 0 ? linked.bitcoin : linked.evm;
    assert.equal(linkedRecipients([maya], '@Maya', row)[0]?.address, expected);
    assert.deepEqual(linkedRecipients([maya], 'maya', { ...row, address: expected }), []);
    if (id > 0) assert.equal(linkedRecipients([maya], 'maya', { ...row, unit: 'USDC' })[0]?.address, linked.evm);
  }
  assert.equal(linkedRecipients([maya], 'maya', asset(-1, 'USDT', '1'))[0]?.address, linked.solana_devnet);
  const old = { ...maya, wallets: [{ address: linked.address, solana_devnet: linked.solana_devnet }] };
  const similar = { ...maya, name: 'Maya2', id: 43 };
  for (const chain of [0, 1, 9999]) {
    assert.deepEqual(linkedRecipients([old, similar], 'maya', asset(chain, 'BTC', '1')), []);
  }
});

test('distinct wallets stay selectable and a changed profile cannot redirect an approved name', async () => {
  const row = asset(10, 'ETH', '1');
  const other = { ...linked, address: 'b'.repeat(64), name: 'Spending', evm: '0x' + 'c'.repeat(40) };
  const profile = { ...maya, wallets: [linked, other] };
  const hits = linkedRecipients([profile], 'may', row);
  assert.deepEqual(hits.map(h => h.wallet), ['Savings', 'Spending']);
  const person = hits[1]!;
  await checkPayee({ profiles: async () => [profile] }, row, person, other.evm);
  for (const updated of [maya, { ...profile, id: 100 }, { ...profile, name: 'Maya2' },
    { ...profile, wallets: [{ ...other, evm: linked.evm }] }]) {
    await assert.rejects(checkPayee({ profiles: async () => [updated] }, row, person, other.evm), /changed/);
  }
  await assert.rejects(checkPayee({ profiles: async () => [profile] }, { ...row, chain: 1 }, person, other.evm), /changed/);
});
