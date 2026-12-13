import type { Label } from '../../labels.ts';
import type { ActivityEntry } from '../../services/wallet.ts';

export const filters = ['All', 'Payments', 'Rewards'] as const;
export type Filter = (typeof filters)[number];

export function matches(entry: ActivityEntry, filter: Filter) {
  const reward = entry.direction === 'received' && (entry.kind === 'mining' || entry.kind === 'fees');
  return filter === 'All' || (filter === 'Rewards') === reward;
}

export function displayedAmount(entry: ActivityEntry) {
  // Unstaking requests and commission changes only cost their fee.
  if (entry.direction === 'sent' && (entry.note === 'unstake' || entry.note === 'commission')) {
    return entry.fee ?? entry.amount;
  }
  return entry.amount;
}

type Description = { title: Label; subtitle: Label; party?: 'to' | 'from' | 'behind' | 'locked' };

export function describe(entry: ActivityEntry): Description {
  if (entry.direction === 'sent') {
    switch (entry.note) {
      case 'staked': return { title: 'Staked', subtitle: 'Behind a validator', party: 'behind' };
      case 'unstake': return { title: 'Unstaking', subtitle: 'From a validator', party: 'from' };
      case 'commission': return { title: 'Commission set', subtitle: 'Your validator' };
      default: return { title: 'Sent', subtitle: 'Sent from another app', party: 'to' };
    }
  }
  switch (entry.kind) {
    case 'payment': return { title: 'Received', subtitle: 'Payment', party: 'from' };
    case 'claim': return { title: 'Received', subtitle: 'Locked payment', party: 'locked' };
    case 'refund': return { title: 'Refunded', subtitle: 'A locked payment nobody claimed' };
    case 'fees': return entry.counterparty
      ? { title: 'Staking reward', subtitle: 'From a validator', party: 'from' }
      : { title: 'Validator fees', subtitle: "Your share of the hour's fees" };
    case 'mining': return { title: 'Mining reward', subtitle: "Your share of the hour's new ORN" };
    case 'unstaked': return { title: 'Unstaked', subtitle: 'Back from staking' };
    default: return { title: 'Received', subtitle: "Not in the network's history", party: 'from' };
  }
}

// Rust supplies entries newest first. Group by local calendar day, including
// across DST transitions. The visible range is bounded by the caller.
export function groupDays(entries: readonly ActivityEntry[]) {
  const days: { date: Date; entries: ActivityEntry[] }[] = [];
  let last: (typeof days)[number] | undefined;
  for (const entry of entries) {
    const date = new Date(entry.time * 1000);
    date.setHours(0, 0, 0, 0);
    if (!last || last.date.getTime() !== date.getTime()) {
      last = { date, entries: [] };
      days.push(last);
    }
    last.entries.push(entry);
  }
  return days;
}
