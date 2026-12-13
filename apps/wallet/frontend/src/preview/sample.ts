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
      direction: 'received', fee: null, note: null, kind: null, counterparty: null,
      time: Math.floor(now.getTime() / 1000) - minutesAgo * 60, amount, ...fields,
    });
  }
  if (!empty) {
    if (incoming) add(0, '50', { kind: 'payment', counterparty: 'Mira' });
    add(4, '125', { kind: 'payment', counterparty: 'Alex Morgan' });
    add(19, '0.83421904', { kind: 'mining' });
    add(48, '32.5', { direction: 'sent', fee: '0.0325', counterparty: 'Jules' });
    add(79, '1.48483', { kind: 'fees', counterparty: 'Northstar' });
    add(139, '0.821478', { kind: 'mining' });
    add(155, '18.25', { kind: 'payment', counterparty: 'River Chen' });
    add(1470, '12.75', { direction: 'sent', fee: '0.01275', counterparty: 'Mira' });
    add(1530, '0.09786', { kind: 'fees' });
    add(1650, '2,500', { direction: 'sent', note: 'staked', fee: '0.000001', counterparty: 'Northstar' });
    add(1700, '0.000000001', { kind: 'claim', counterparty: 'Demo escrow' });
    add(1760, '10', { kind: 'refund' });
    add(3010, '40', { kind: 'unstaked' });
    add(3130, '40', { direction: 'sent', note: 'unstake', fee: '0.000001', counterparty: 'Northstar' });
  }
  return {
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
  return {
    async onSwitch() { return () => {}; },
    async read() {
      if (scenario === 'Offline') throw new Error('Simulated offline');
      return sampleSnapshot(scenario);
    },
  };
}
