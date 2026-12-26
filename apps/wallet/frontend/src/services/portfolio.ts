import type { ProfileChallenge } from './management.ts';
import type { TransferQuote, TransferReceipt } from './payments.ts';
import { isSolanaAddress } from './payments.ts';
import type { Unit } from './wallet.ts';

export interface Network { chain: number; name: string; units: string[] }
export interface Catalog {
  orien?: string | null;
  networks: Network[];
  addresses: { bitcoin: string; evm: string; solana: string } | null;
  canSend: boolean;
}
export interface Summary { network: string; unit: string; recipient: string; amount: string; fee: string; estimate: boolean }
export interface Review { id: number; summary: Summary }
export interface TransferTarget { chain: number; unit: string; action: 'Send' | 'Receive' }
export interface PhoneTransfers {
  edit: () => void;
  receive: (row: Holding) => void;
  send: (row: Holding, quote: (recipient: string, amount: string, active: () => boolean, person?: Payee) => Promise<void>) => void;
}
export interface NetworkHome {
  balance: string | null; unit: string; canSend: boolean; locked: boolean;
  refresh: () => void; loading: boolean;
  tokens: { unit: string; balance: string | null; select: () => void }[];
  send: () => void; receive: () => void;
}
export interface Receipt {
  time?: number; history?: Receipt[]; summary: Summary; hash: string; status: string;
  stale?: boolean; observedAt?: number | null; canRetry?: boolean; replacedBy?: string;
}
export interface Payment {
  hash: string; time: number; sent: boolean; amount: string; peer: string | null;
  fee: string | null; finalized: boolean; note?: 'buy' | 'exchange';
}
export interface HistoryPage {
  entries: Payment[]; next: string | null; incomplete: boolean; since: number | null; through: number | null;
}

// Local receipts can predate the fetched page or the explorer's index.
// Always prefer the chain timestamp and amount when the two overlap.
export function payments(page: HistoryPage | undefined, receipt: Receipt | null | undefined, unit?: string) {
  const rows = new Map<string, Payment>();
  for (const r of receipt ? [receipt, ...(receipt.history ?? [])] : []) {
    if (r.time && r.summary.unit === unit && (r.status === 'Confirmed' || r.status === 'finalized')) {
      rows.set(r.hash, { hash: r.hash, time: r.time, amount: r.summary.amount, peer: r.summary.recipient,
        fee: null, sent: true, finalized: true });
    }
  }
  for (const row of page?.entries ?? []) {
    const local = rows.get(row.hash);
    rows.set(row.hash, row.sent && !row.peer && local?.amount === row.amount ? { ...row, peer: local.peer } : row);
  }
  return [...rows.values()].sort((a, b) => b.time - a.time);
}

export type Balances = Record<string, string | null>;
export type DappRequest = { kind: 'catalog' | 'setup' }
  | { kind: 'dapp_icon'; origin: string; icons: string[] }
  | { kind: 'dapp_review'; call: { chain: number; account: string; method: string; origin: string; params: unknown; binding: string; expires: number } }
  | { kind: 'orien_review'; call: { account: string; origin: string; nonce: string; binding: string; expires: number } }
  | { kind: 'orien_link_review'; call: { challenge: ProfileChallenge; origin: string; binding: string; expires: number } }
  | { kind: 'orien_link_approve'; id: number; binding: string }
  | { kind: 'orien_approve'; id: number; binding: string }
  | { kind: 'orien_payment_review'; call: { account: string; origin: string; to: string; amount: string; binding: string; expires: number } }
  | { kind: 'orien_payment_approve'; id: number; binding: string }
  | { kind: 'dapp_approve'; id: number; binding: string }
  | { kind: 'solana_dapp_review'; call: { account: string; method: string; origin: string; params: unknown; binding: string; expires: number } }
  | { kind: 'solana_dapp_approve'; id: number; binding: string };
type Request = DappRequest | { kind: 'prices' | 'solana_usdt' }
  | { kind: 'history'; chain: number; unit: string; cursor: string | null }
  | { kind: 'balances' | 'receipt'; chain: number }
  | { kind: 'quote'; chain: number; unit: string; amount: string; to: string }
  | { kind: 'rebroadcast'; chain: number; hash: string }
  | { kind: 'send'; id: number };

export interface PayableProfile {
  id: number; name: string; picture?: string | null;
  wallets: { address: string; name?: string | null; solana_devnet?: string; bitcoin?: string; evm?: string }[];
}
export interface Payee {
  id: number; name: string; picture?: string | null; wallet?: string | null;
  orn: string; address: string; chain: number;
}

export interface PortfolioClient {
  profiles(term: string): Promise<PayableProfile[]>;
  picture(name: string): Promise<string>;
  request<T>(owner: string, request: Request): Promise<T>;
  verifiedSolana(owner: string, address: string): void;
  refreshSolana(): Promise<void>;
  history(): Promise<{ swaps?: unknown }>;
  usdt<T extends TransferQuote | TransferReceipt | null>(owner: string, request:
    { kind: 'quote'; asset: 'USDT'; to: string; amount: string } | { kind: 'send'; id: number } | { kind: 'receipt' }): Promise<T>;
}

export interface Holding {
  chain: number; name: string; unit: string; balance: string | null; address?: string | null; existing?: Unit;
  /** More of it that is still the person's, locked in sell orders. It counts in what the wallet is worth. */
  inOrders?: string;
}

// Only the open network retries. The portfolio overview already queries every
// network at once. Never replay an unlock, transfer, or receipt lookup here.
export async function loadNetworkBalances(
  client: Pick<PortfolioClient, 'request'>, owner: string, chain: number, units: string[],
  publish: (values: Balances) => void, signal: AbortSignal,
) {
  if (signal.aborted) return;
  const read = async (): Promise<Balances> => chain === -1
    ? { USDT: await client.request<string>(owner, { kind: 'solana_usdt' }) }
    : client.request<Balances>(owner, { kind: 'balances', chain });
  const values: Balances = {};
  let stop!: () => void;
  const stopped = new Promise<void>(resolve => { stop = resolve; });
  signal.addEventListener('abort', stop, { once: true });
  // Bound the whole read, including a native call that never settles. Its late
  // result must not replace a newer balance after the user presses Retry.
  const deadline = setTimeout(stop, 20_000);
  let pause: ReturnType<typeof setTimeout> | undefined;
  try {
    for (const delay of [0, 800, 2500]) {
      if (delay) {
        const ready = new Promise<boolean>(resolve => { pause = setTimeout(() => resolve(true), delay); });
        if (!await Promise.race([ready, stopped])) return;
      }
      if (signal.aborted) return;
      const result = await Promise.race([read().catch(() => null), stopped]);
      if (signal.aborted || result === undefined) return;
      if (!result) continue;
      // EVM can return a partial set. A missed token on a later attempt
      // must not erase one we already obtained during this refresh.
      for (const unit of units) {
        const amount = result[unit];
        if (amount != null) values[unit] = amount;
      }
      publish({ ...values });
      if (units.every(unit => values[unit] != null)) return;
    }
  } finally {
    clearTimeout(pause);
    clearTimeout(deadline);
    signal.removeEventListener('abort', stop);
  }
}

export const key = (row: Holding) => row.chain + '/' + row.unit;
export function quantity(balance: string | null) {
  if (!balance) return null;
  const amount = Number(balance.replaceAll(',', ''));
  return Number.isFinite(amount) ? amount : null;
}

// Use floating point only for the approximate fiat display. All transfer
// quantities cross the bridge as decimal strings and are parsed in Rust.
export function valuation(rows: Holding[], prices: Record<string, number | null>) {
  let sum = 0, partial = false, known = false;
  for (const row of rows) {
    const free = quantity(row.balance);
    const amount = free === null ? null : free + (quantity(row.inOrders ?? null) ?? 0);
    const price = prices[row.unit];
    if (amount === null || (amount !== 0 && !price)) { partial = true; continue; }
    if (price) { sum += amount * price; known = true; }
  }
  return { total: known && (!partial || sum !== 0) ? sum : null, partial };
}

export function visible(rows: Holding[], hideEmpty: boolean, hidden: string[], all: boolean) {
  return rows.filter(row => all || row.unit === 'ORN' ||
    (!hidden.includes(key(row)) && (!hideEmpty || quantity(row.balance) !== 0)));
}

// Presentation order only. Rust owns the supported assets, RPCs and signing IDs.
export const networkTabs = [
  { id: 0, label: 'Bitcoin', unit: 'BTC', logo: 'bitcoin' },
  { id: 1, label: 'Ethereum', unit: 'ETH', logo: 'ethereum' },
  { id: 56, label: 'BNB', unit: 'BNB', logo: 'binance-smart-chain' },
  { id: 8453, label: 'Base', unit: 'ETH', logo: 'base' },
  { id: 42161, label: 'Arbitrum', unit: 'ETH', logo: 'arbitrum-one' },
  { id: 137, label: 'Polygon', unit: 'POL', logo: 'polygon' },
  { id: 43114, label: 'Avalanche', unit: 'AVAX', logo: 'avalanche' },
  { id: 10, label: 'Optimism', unit: 'ETH', logo: 'optimism' },
] as const;

export function usernameTerm(text: string) {
  const term = text.trim().replace(/^@/, '').toLowerCase();
  return /^[a-z0-9_]{2,20}$/.test(term) ? term : '';
}

// Only select the verified receiving field for this network. Native quote
// validation remains authoritative for address checksums and transaction rules.
export function linkedRecipients(profiles: PayableProfile[], term: string, row: Holding): Payee[] {
  const query = usernameTerm(term);
  if (!query || !Array.isArray(profiles)) return [];
  const exact = profiles.filter(p => p.name?.toLowerCase() === query);
  return (exact.length ? exact : profiles).flatMap(p => {
    if (!Number.isSafeInteger(p.id) || !/^[a-z0-9_]{3,20}$/i.test(p.name)
        || !p.name.toLowerCase().includes(query) || !Array.isArray(p.wallets)) return [];
    return p.wallets.flatMap(w => {
      if (!/^[a-f0-9]{64}$/.test(w.address)) return [];
      const chain = row.chain;
      const address = chain === -1 ? w.solana_devnet : chain === 0 ? w.bitcoin
        : networkTabs.some(n => n.id === chain) ? w.evm : undefined;
      if (!address || (chain === -1 ? !isSolanaAddress(address) : chain === 0
        ? !/^bc1q[ac-hj-np-z02-9]{38}$/.test(address) : !/^0x[0-9a-fA-F]{40}$/.test(address))) return [];
      if (chain > 0 ? address.toLowerCase() === row.address?.toLowerCase() : address === row.address) return [];
      return [{ id: p.id, name: p.name, picture: p.picture, wallet: w.name, orn: w.address, address, chain }];
    });
  });
}

export async function checkPayee(client: Pick<PortfolioClient, 'profiles'>, row: Holding, person: Payee, address: string) {
  const changed = 'This wallet link changed. Search for the recipient again.';
  const term = usernameTerm(person.name);
  if (!term || person.address !== address || person.chain !== row.chain) throw changed;
  let profiles: PayableProfile[];
  try { profiles = await client.profiles(term); }
  catch { throw 'Couldn’t check this wallet link. Try again.'; }
  if (!linkedRecipients(profiles, term, row).some(next => next.id === person.id && next.name === person.name
    && next.orn === person.orn && next.address === address && next.wallet === person.wallet)) throw changed;
}

// Group after filtering so a hidden balance cannot affect the visible order.
// Stable sort keeps the wallet tab order within each funding tier.
const portfolioNetworks = [
  { id: -2, unit: 'ORN', logo: 'ORN' },
  { id: -1, unit: 'SOL', logo: 'SOL' },
  ...networkTabs,
] as const;

export function groupHoldings(rows: Holding[]) {
  return portfolioNetworks.flatMap(network => {
    const assets = rows.filter(row => row.chain === network.id);
    if (!assets.length) return [];
    const funded = assets.some(row => (quantity(row.balance) ?? 0) > 0);
    return [{
      ...network, name: assets[0]!.name, assets,
      priority: network.unit === 'ORN' ? 0 : funded ? 1 : 2,
    }];
  }).sort((a, b) => a.priority - b.priority);
}
