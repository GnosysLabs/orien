import type { Label } from '../../labels.ts';
import type { Messenger } from '../../services/messages.ts';
import { ownPayment } from '../../services/explorer.ts';
import type { Known } from '../../services/lookalike.ts';
import type { ActivityEntry, Snapshot, Unit } from '../../services/wallet.ts';

export const directions = ['All', 'Sent', 'Received'] as const;
export const filters = [...directions, 'Payments', 'Rewards', 'Mining', 'Staking', 'Exchange'] as const;
export const periods = ['All time', 'Today', '7 days', '30 days'] as const;
// SOL has no rewards or staking, but it is what trades are paid in.
const solFilters: readonly Filter[] = [...directions, 'Exchange'];
export const filtersFor = (unit: string): readonly Filter[] =>
  unit === 'ORN' ? filters : unit === 'SOL' ? solFilters : directions;
export type Filter = (typeof filters)[number];
export type Period = (typeof periods)[number];

export function startOfPeriod(period: Period, now = new Date()) {
  if (period === 'All time') return 0;
  const start = new Date(now);
  start.setHours(0, 0, 0, 0);
  start.setDate(start.getDate() - (period === 'Today' ? 0 : period === '7 days' ? 6 : 29));
  return start.getTime() / 1000;
}

/** A trade on the Exchange. Its other side is a one-off account, not someone to pay or look up. */
export function isTrade(entry: ActivityEntry) {
  return entry.kind === 'claim' || entry.kind === 'refund'
    || entry.note === 'sell' || entry.note === 'sold' || entry.note === 'buy' || entry.note === 'exchange';
}

// Trades are under All and Exchange alone.
export function matches(entry: ActivityEntry, filter: Filter) {
  if (isTrade(entry)) return filter === 'All' || filter === 'Exchange';
  const reward = entry.direction === 'received' && (entry.kind === 'mining' || entry.kind === 'fees');
  switch (filter) {
    case 'All': return true;
    case 'Payments': return !reward;
    case 'Rewards': return reward;
    case 'Sent': return entry.direction === 'sent';
    case 'Received': return entry.direction === 'received';
    case 'Mining': return entry.kind === 'mining';
    case 'Staking': return entry.kind === 'fees' || entry.kind === 'unstaked' || !!entry.note;
    case 'Exchange': return false;
  }
}

export function displayedAmount(entry: ActivityEntry) {
  // Unstaking requests and commission changes only cost their fee.
  if (entry.direction === 'sent' && (entry.note === 'unstake' || entry.note === 'commission')) {
    return entry.fee ?? entry.amount;
  }
  return entry.amount;
}

type Description = { title: Label; subtitle: Label; party?: 'to' | 'from' | 'behind' };

export function describe(entry: ActivityEntry): Description {
  if (entry.direction === 'sent') {
    switch (entry.note) {
      case 'staked': return { title: 'Staked', subtitle: 'Behind a validator', party: 'behind' };
      case 'unstake': return { title: 'Unstaking', subtitle: 'From a validator', party: 'from' };
      case 'commission': return { title: 'Commission set', subtitle: 'Your validator' };
      case 'sell': return { title: 'Sell order', subtitle: 'Exchange' };
      case 'sold': return { title: 'Sold ORN', subtitle: 'Exchange' };
      case 'buy': return { title: 'Buy order', subtitle: 'Exchange' };
      case 'staked-elsewhere': return { title: 'Staked', subtitle: 'On another device' };
      case 'staking-elsewhere': return { title: 'Staking change', subtitle: 'On another device' };
      default:
        // The balance fell and the network's history has no payment for it:
        // nearly always staking, which history leaves out.
        if (!entry.counterparty && entry.kind !== 'payment') return { title: 'Sent or staked', subtitle: 'On another device' };
        return { title: ownPayment('sent', entry.counterparty) ?? 'Sent', subtitle: 'Payment', party: 'to' };
    }
  }
  if (entry.note === 'exchange') return { title: 'Received', subtitle: 'Exchange' };
  switch (entry.kind) {
    case 'payment': return { title: ownPayment('received', entry.counterparty) ?? 'Received', subtitle: 'Payment', party: 'from' };
    case 'claim': return { title: 'Bought ORN', subtitle: 'Exchange' };
    case 'refund': return { title: 'Returned from sell order', subtitle: 'Exchange' };
    case 'fees': return entry.counterparty
      ? { title: 'Staking reward', subtitle: 'From a validator', party: 'from' }
      : { title: 'Validator reward', subtitle: 'What your validator earned this hour' };
    case 'mining': return { title: 'Mining reward', subtitle: "Your share of the hour's new ORN" };
    case 'unstaked': return { title: 'Stake returned', subtitle: 'Back from staking' };
    default: return { title: 'Received', subtitle: 'No details recorded', party: 'from' };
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
export function indexActivity(entries: readonly (ActivityEntry & { imitates?: Known })[], contacts?: Snapshot['contacts']) {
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

export type Row = ReturnType<typeof indexActivity>[number] & {
  avatar?: { name: string; file?: string | null; load?: Messenger['picture']; kind?: 'room'; id?: number; look?: null };
};

export function shortName(entry: ActivityEntry) {
  if (isTrade(entry)) return undefined;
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
