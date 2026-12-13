import type { ActivityEntry, Snapshot, WalletSource } from '../services/wallet.ts';

export const scenarios = ['Sample data', 'Incoming payment', 'Empty wallet', 'Catching up', 'Offline'] as const;
export type Scenario = (typeof scenarios)[number];

// Deliberately non-address identifiers. The same snapshot types feed the
// native view. There is no filesystem, network or native access in this source.
export function sampleSnapshot(scenario: Scenario, now = new Date()): Snapshot {
  const empty = scenario === 'Empty wallet';
  const waiting = scenario === 'Catching up';
  const incoming = scenario === 'Incoming payment';
  const entries: ActivityEntry[] = [];
  function add(minutesAgo: number, amount: string, fields: Partial<ActivityEntry>) {
    entries.push({
      direction: 'received', confirmed: true, fee: null, note: null, kind: null, counterparty: null,
      time: Math.floor(now.getTime() / 1000) - minutesAgo * 60, amount, ...fields,
    });
  }
  if (!empty) {
    if (incoming) add(0, '50', { kind: 'payment', counterparty: 'Mira Lin' });
    add(4, '125', { kind: 'payment', counterparty: 'Alex Morgan' });
    add(19, '0.83421904', { kind: 'mining' });
    add(48, '32.5', { direction: 'sent', fee: '0.0325', total: '32.5325', name: 'Jules Park', counterparty: '84be2cfe…3bc7a1f0' });
    add(79, '1.48483', { kind: 'fees', counterparty: 'Northstar' });
    add(139, '0.821478', { kind: 'mining' });
    add(155, '18.25', { kind: 'payment', counterparty: 'River Chen' });
    add(1470, '12.75', { direction: 'sent', fee: '0.01275', counterparty: 'Mira Lin' });
    add(1530, '0.09786', { kind: 'fees' });
    add(1650, '2,500', { direction: 'sent', note: 'staked', fee: '0.000001', counterparty: 'Northstar' });
    add(1700, '0.000000001', { kind: 'claim', counterparty: 'Demo escrow' });
    add(1760, '10', { kind: 'refund' });
    add(3010, '40', { kind: 'unstaked' });
    add(3130, '40', { direction: 'sent', note: 'unstake', fee: '0.000001', counterparty: 'Northstar' });
  }
  return {
    walletName: 'Main wallet',
    hashrate: empty || waiting ? undefined : '8.42 kH/s',
    otherAssets: [
      {
        unit: 'SOL', balance: empty ? '0' : '8.4621',
        entries: empty ? [] : [
          { direction: 'received', time: Math.floor(now.getTime() / 1000) - 4260, kind: 'payment',
            counterparty: 'Alex Morgan', amount: '0.4621', fee: null, note: null, confirmed: true },
        ],
      },
      {
        unit: 'USDC', balance: empty ? '0' : '620',
        entries: empty ? [] : [
          { direction: 'received', time: Math.floor(now.getTime() / 1000) - 90000, kind: 'payment',
            counterparty: 'River Chen', amount: '120', fee: null, note: null, confirmed: true },
        ],
      },
    ],
    overview: {
      address: 'sample-only',
      balance: waiting ? null : empty ? '0' : incoming ? '12,534.567891234' : '12,484.567891234',
      staked: waiting || empty ? null : '2,500',
      answered: waiting ? 3 : 16, validators: 16, quorum: !waiting, epoch: 4_218,
    },
    entries,
  };
}

export function sampleSource(scenario: Scenario): WalletSource {
  // Deliberately invalid destinations, even in a QR code or on the clipboard.
  const wallets = [
    { address: 'sample-main-only', name: 'Main wallet' },
    { address: 'sample-savings-only', name: 'Savings', icon: '🌙' },
    { address: 'sample-mining-only', name: 'Mining' },
  ];
  let active = wallets[0]!;
  let notify: (() => void) | undefined;
  const balances = [sampleSnapshot(scenario).overview.balance, '3,250', '41.005'];
  return {
    controls: {
      choose(address) {
        const found = wallets.find(w => w.address === address);
        if (found) { active = found; notify?.(); }
      },
      async balances() {
        return Object.fromEntries(wallets.map((w, i) => [w.address, balances[i] ?? '—']));
      },
    },
    async onSwitch(callback) {
      notify = callback;
      return () => { notify = undefined; };
    },
    async read() {
      if (scenario === 'Offline') throw new Error('Simulated offline');
      const data = sampleSnapshot(scenario);
      const index = wallets.indexOf(active);
      return {
        ...data, wallets, walletName: active.name,
        solanaAddress: index === 2 ? null : 'sample-sol-' + active.address,
        overview: { ...data.overview, address: active.address, balance: balances[index] ?? null,
          staked: index === 0 ? data.overview.staked : null },
        entries: index === 0 ? data.entries : index === 1 ? [] : data.entries.filter(row => row.kind === 'mining'),
        otherAssets: index === 0 ? data.otherAssets : data.otherAssets?.map(asset => ({
          ...asset, balance: index === 1 ? '0' : null, entries: [],
        })),
      };
    },
  };
}
