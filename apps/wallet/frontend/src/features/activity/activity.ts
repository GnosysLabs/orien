import type { Label } from '../../labels.ts';
import type { ActivityEntry, Snapshot, Unit } from '../../services/wallet.ts';
import { formatAmount } from '../../services/amount.ts';

export const directions = ['All', 'Sent', 'Received'] as const;
export const filters = [...directions, 'Payments', 'Rewards', 'Mining', 'Staking'] as const;
export const periods = ['All time', 'Today', '7 days', '30 days'] as const;
export type Filter = (typeof filters)[number];
export type Period = (typeof periods)[number];

export function startOfPeriod(period: Period, now = new Date()) {
  if (period === 'All time') return 0;
  const start = new Date(now);
  start.setHours(0, 0, 0, 0);
  start.setDate(start.getDate() - (period === 'Today' ? 0 : period === '7 days' ? 6 : 29));
  return start.getTime() / 1000;
}

export function matches(entry: ActivityEntry, filter: Filter) {
  const reward = entry.direction === 'received' && (entry.kind === 'mining' || entry.kind === 'fees');
  switch (filter) {
    case 'All': return true;
    case 'Payments': return !reward;
    case 'Rewards': return reward;
    case 'Sent': return entry.direction === 'sent';
    case 'Received': return entry.direction === 'received';
    case 'Mining': return entry.kind === 'mining';
    case 'Staking': return entry.kind === 'fees' || entry.kind === 'unstaked' || !!entry.note;
  }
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
      default: return { title: 'Sent', subtitle: entry.counterparty || entry.kind === 'payment'
        ? 'Payment' : 'Sent from another app', party: 'to' };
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
export function groupDays<T extends ActivityEntry>(entries: readonly T[]) {
  const days: { date: Date; entries: T[] }[] = [];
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

// An open order can get a new timestamp when it settles. For older history
// without a reference, use immutable fields and distinguish identical siblings.
export function indexActivity(entries: readonly ActivityEntry[], contacts?: Snapshot['contacts']) {
  const seen = new Map<string, number>();
  return entries.map(entry => {
    const identity = entry.reference ? JSON.stringify([entry.direction, entry.reference])
      : JSON.stringify([entry.direction, entry.time, entry.counterparty,
        entry.kind, entry.note, entry.amount, entry.fee]);
    const occurrence = seen.get(identity) ?? 0;
    seen.set(identity, occurrence + 1);
    const name = (entry.counterparty && contacts?.[entry.counterparty]) || entry.name;
    return { ...entry, name, key: identity + occurrence };
  });
}

export type Row = ReturnType<typeof indexActivity>[number];

export function shortName(entry: ActivityEntry) {
  if (entry.name) return entry.name;
  return entry.counterparty && compact(entry.counterparty);
}

export function compact(value: string) {
  return value.length > 24 ? value.slice(0, 8) + '…' + value.slice(-6) : value;
}

export function includesAddress(value: string, query: string, unit: Unit) {
  const contains = (text: string) => unit === 'ORN'
    ? text.toLowerCase().includes(query.toLowerCase()) : text.includes(query);
  return contains(value) || contains(compact(value));
}

export function activitySearch(query: string, unit: Unit, t: (key: Label) => string) {
  const lower = query.toLowerCase();
  const number = query.replaceAll(',', '').replace(/^[+−-]/, '');
  const numeric = /^\d*\.?\d+$/.test(number);
  return (row: ActivityEntry) => {
    if (numeric) {
      if ((/^[−-]/.test(query) && row.direction !== 'sent') ||
          (query.startsWith('+') && row.direction !== 'received')) return false;
      if ([displayedAmount(row), row.fee, row.total].some(value =>
        value && formatAmount(value, true).replaceAll(',', '').includes(number))) return true;
      // Short numeric amounts shouldn't match the digits in every address.
      if (query.length < 4 || query !== number || number.includes('.')) return false;
    }
    const { title, subtitle } = describe(row);
    return [row.name, t(title), t(subtitle), row.kind === 'mining' && t('Hourly payout')]
      .some(text => text && text.toLowerCase().includes(lower)) ||
      [row.counterparty, row.reference].some(value => value && includesAddress(value, query, unit));
  };
}
