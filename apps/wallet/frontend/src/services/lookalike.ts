// Address poisoning: someone makes an address with the first and last
// characters of one you know, and sends you next to nothing from it. It then
// sits in your activity, waiting to be copied in place of the real one.
// Used by the 2.0 app, and by the phone app through window.OrienV1.

export interface Known { address: string; name?: string | null }

/** What this needs of a payment, on any network. */
export interface Paid {
  direction: 'sent' | 'received';
  counterparty?: string | null;
  amount: string;
  time: number;
  kind?: string | null;
  note?: string | null;
}

const hex = /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/;

// Compared without the part every address of its kind has, and without case:
// "6bWD" passes for "6Bwd" at a glance.
function plain(address: string) {
  return address.toLowerCase().replace(/^(?:0x|bc1[qp])/, '');
}

/** The same address: only Solana's and Bitcoin's older ones tell a from A. */
function same(a: string, b: string) {
  return a === b || (hex.test(plain(a)) && plain(a) === plain(b));
}

/** How many characters two addresses share at the start, and at the end. */
export function shared(a: string, b: string): [number, number] {
  const [x, y] = [a.toLowerCase(), b.toLowerCase()];
  const most = Math.min(x.length, y.length);
  let start = 0;
  while (start < most && x[start] === y[start]) start++;
  let end = 0;
  while (end < most - start && x[x.length - 1 - end] === y[y.length - 1 - end]) end++;
  return [start, end];
}

/** Whether `a` could be taken for `b`, which it is not. By chance alone two
 * addresses match this far less than once in a hundred million. */
export function resembles(a: string, b: string) {
  if (same(a, b)) return false;
  const [x, y] = [plain(a), plain(b)];
  if (hex.test(x) !== hex.test(y)) return false;
  if (x === y) return true;
  const [start, end] = shared(x, y);
  return start >= 3 && end >= 3 && start + end >= (hex.test(x) ? 7 : 6);
}

// Worth a few cents at most.
const small: Readonly<Record<string, number>> = {
  ORN: 1, SOL: 0.001, USDC: 0.1, USDT: 0.1, BTC: 0.00001, ETH: 0.00005, BNB: 0.0001, POL: 0.1, AVAX: 0.005,
};

const amountOf = (entry: Paid) => Number(entry.amount.replaceAll(',', ''));

/** Next to nothing: what came in is worth cents, or what went out is 0
 * (anyone can write a payment of 0 tokens from your address). */
export function tiny(entry: Paid, unit: string) {
  const amount = amountOf(entry);
  return entry.direction === 'sent' ? amount === 0 : amount <= (small[unit] ?? 0);
}

const payment = (entry: Paid) => !!entry.counterparty && !entry.note && (!entry.kind || entry.kind === 'payment');

/** Activity in one unit. SOL, USDC and USDT share their addresses, so pass them together. */
export interface History { unit: string; entries: readonly Paid[] }

/**
 * The address `address` is made to look like: one you saved or own (`known`),
 * or one you really paid or were paid by. Undefined for an address you saved.
 */
export function imitated(address: string, known: Iterable<Known>, history: readonly History[]): Known | undefined {
  const saved = [...known];
  if (saved.some(one => same(one.address, address))) return undefined;
  const like = saved.find(one => resembles(address, one.address));
  if (like) return like;
  // When someone was already tricked, both were paid: the first one is real.
  let since = Infinity;
  let first: { address: string; time: number } | undefined;
  for (const { unit, entries } of history) {
    for (const entry of entries) {
      if (!payment(entry) || tiny(entry, unit)) continue;
      const other = entry.counterparty!;
      if (same(other, address)) since = Math.min(since, entry.time);
      else if (resembles(address, other) && (!first || entry.time < first.time)) first = { address: other, time: entry.time };
    }
  }
  return first && first.time < since ? { address: first.address } : undefined;
}

/** Marks the payments to tuck away: next to nothing, and from (or, for 0, to) a lookalike. */
export function markSuspicious<T extends Paid>(entries: readonly T[], unit: string, known: Iterable<Known>, history: readonly History[]) {
  const saved = [...known];
  const found = new Map<string, Known | undefined>();
  return entries.map((entry): T & { imitates?: Known } => {
    if (!payment(entry) || !tiny(entry, unit)) return entry;
    const address = entry.counterparty!;
    if (!found.has(address)) found.set(address, imitated(address, saved, history));
    const imitates = found.get(address);
    return imitates ? { ...entry, imitates } : entry;
  });
}
