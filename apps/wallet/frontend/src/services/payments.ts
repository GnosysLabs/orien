import officialWallets from './official.json' with { type: 'json' };
import type { ActivityEntry, Snapshot, Unit } from './wallet.ts';
import type { Look } from './community.ts';
import { imitated, markSuspicious, type History, type Known } from './lookalike.ts';

export interface Quote {
  amount: string | null;
  fee: string | null;
  total: string | null;
  after: string | null;
  problem: string | null;
}

export interface Payment {
  to: string;
  amount: string;
  fee: string;
  total: string;
}

export interface PaymentState {
  sequence: string;
  most: string | null;
  approval: 'device' | 'preview' | 'unavailable';
  notice?: string | null;
  pending?: (Payment & { digest: string }) | null;
  blocked?: string | null;
}

export interface Review {
  to: string;
  amount: string;
  fee: string;
  sequence: string;
  balance: string | null;
  resume: string | null;
}

export interface Receipt extends Payment {
  reference: string;
  seconds: number;
  warning?: string | null;
}

export interface Recipient {
  address: string;
  name: string;
  icon?: string | null;
  picture?: string | null;
  source?: 'own' | 'official' | 'network';
}

export interface RecipientProfile {
  // Their Orien Network account. An address with one is saved as that person.
  id?: number | null;
  name?: string;
  wallet_name?: string | null;
  picture?: string | null;
  /** What they wear from the Rays shop, when the Market says so. */
  look?: Look | null;
}

// Live windows on the previous desktop build return just a picture filename.
export function recipientProfile(value: RecipientProfile | string | undefined) {
  return typeof value === 'string' ? { picture: value } : value;
}

export type SolanaUnit = 'SOL' | 'USDC';
/** The stablecoins that swap with SOL; SOL is always the other side. */
export type SwapCoin = 'USDC' | 'USDT';
export type SwapUnit = 'SOL' | SwapCoin;
export interface TransferQuote {
  id: number;
  recipient: string;
  amount: string;
  fee: string;
  total: string;
  after: string;
  account_deposit: string | null;
}
export interface TransferReceipt {
  time?: number;
  asset?: SwapUnit;
  amount: string;
  recipient: string;
  signature: string;
  state: 'pending' | 'confirmed' | 'finalized' | 'failed' | 'expired';
}
export interface SwapQuote {
  id: number;
  pay: string;
  receive: string;
  minimum: string;
  fee: string;
  deposit: string;
  /** The stablecoin on the other side of SOL, whose account the deposit opens. */
  token: SwapCoin;
  /** Jupiter pays Solana's fee, for a wallet without the SOL to pay it. */
  gasless?: boolean;
  /** Jupiter's fee as a percent, such as "0.02%"; null when it takes none. */
  jupiter_fee?: string | null;
}

// `asset` is what you pay. Paying SOL, `to` names the stablecoin; paying a
// stablecoin, `to` is SOL (or left out).
export interface Swaps {
  max(owner: string, asset: SwapUnit, to?: SwapUnit): Promise<string>;
  quote(owner: string, asset: SwapUnit, amount: string, to?: SwapUnit): Promise<SwapQuote>;
  approve(owner: string, id: number): Promise<TransferReceipt>;
  status(owner: string): Promise<TransferReceipt | null>;
}

export interface Transfers {
  swap?: Swaps;
  setup(owner: string): Promise<void>;
  quote(owner: string, asset: SolanaUnit, to: string, amount: string | null): Promise<TransferQuote>;
  send(owner: string, id: number): Promise<TransferReceipt>;
  receipt(owner: string): Promise<TransferReceipt | null>;
}

export function isSolanaAddress(address: string, preview = false) {
  if (preview && /^sample-sol-[\w-]+$/.test(address)) return true;
  if (address.length < 32 || address.length > 44) return false;
  // A 32-byte key can have several base58 lengths. A prefix alone isn't
  // enough to select a recipient. Native review also verifies the wallet key.
  const alphabet = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz';
  let value = 0n;
  for (const char of address) {
    const index = alphabet.indexOf(char);
    if (index < 0) return false;
    value = value * 58n + BigInt(index);
  }
  const zeros = address.match(/^1*/)?.[0].length ?? 0;
  return zeros + (value ? Math.ceil(value.toString(16).length / 2) : 0) === 32;
}

export interface Payments {
  transfers?: Transfers;
  quote(amount: string, balance: string | null): Promise<Quote>;
  submit(owner: string, review: Review): Promise<Receipt>;
  // Without a name: the address must belong to an Orien Network profile, and
  // is saved as that person, under their profile's name, with all their wallets.
  save(owner: string, address: string, name?: string): Promise<SavedContact>;
  // Brings saved people in line with their profiles. True if Contacts changed.
  refreshContacts?(owner: string): Promise<boolean>;
  search?(term: string, unit: Unit): Promise<Recipient[]>;
  pictures?(addresses: string[]): Promise<Record<string, RecipientProfile | string>>;
  picture?(name: string): Promise<string>;
}

export interface SavedContact {
  name: string;
  person: number | null;
  wallets: number;
}

// Each Orien Network member saved as a contact once, with their addresses
// for this unit: their ORN wallets, or the Solana address linked with each
// (SOL and USDC share it).
export function people(snapshot: Snapshot, unit: Unit = 'ORN') {
  return (snapshot.people ?? []).map(({ id, name, wallets }) => ({
    id, name,
    wallets: wallets.flatMap(wallet => {
      const address = unit === 'ORN' ? wallet.address : wallet.solana;
      return address ? [{ address, name: wallet.name || null }] : [];
    }),
  })).filter(person => person.wallets.length);
}

// The saved member an address (ORN or Solana) belongs to.
export function personOf(snapshot: Snapshot, address: string) {
  return snapshot.people?.find(person => person.wallets.some(wallet =>
    wallet.address === address.toLowerCase() || wallet.solana === address));
}

// Names follow profiles: check saved people now and then while the app is
// open, and on a visit to Contacts if it's been a few minutes.
let checked = 0;
export async function refreshPeople(payments: Payments | undefined, owner: string,
  refreshWallet: () => Promise<void> | undefined, every = 300_000) {
  if (!payments?.refreshContacts || Date.now() - checked < every) return;
  checked = Date.now();
  try {
    if (await payments.refreshContacts(owner)) await refreshWallet();
  } catch { checked = Date.now() - every + 60_000; }
}

// Same built-in identities as 1.x. Never award an official badge based on a name.
export const official: Readonly<Record<string, string>> = officialWallets;

export function addressText(text: string, unit: Unit = 'ORN') {
  if (unit !== 'ORN') return text.trim().replace(/^solana:/i, '');
  const value = text.trim().toLowerCase();
  return value.startsWith('orien:') ? value.slice(6).split('?')[0]! : value;
}

export function isRecipient(address: string, preview = false, unit: Unit = 'ORN') {
  if (unit !== 'ORN') return isSolanaAddress(address, preview);
  return /^[0-9a-f]{64}$/i.test(address) || (preview && !address.startsWith('sample-sol-') && /^sample-(orn-[\w-]+|[\w-]+-only)$/.test(address));
}

export function sender(snapshot: Snapshot, unit: Unit) {
  return unit === 'ORN' ? snapshot.overview.address : snapshot.solanaAddress;
}

export function destinations(snapshot: Snapshot, unit: Unit = 'ORN') {
  const preview = snapshot.payment?.approval === 'preview';
  const book = new Map<string, Recipient>();
  function add(person: Recipient) {
    const address = unit === 'ORN' ? person.address.toLowerCase() : person.address;
    if (address !== sender(snapshot, unit) && isRecipient(address, preview, unit)) book.set(address, { ...person, address });
  }
  for (const [address, name] of Object.entries(snapshot.contacts ?? {})) add({ address, name });
  for (const wallet of snapshot.wallets ?? []) {
    const address = unit === 'ORN' ? wallet.address : wallet.solanaAddress;
    if (address) add({ address, name: wallet.name, icon: wallet.icon, source: 'own' });
  }
  if (unit === 'ORN' && !preview) for (const [address, name] of Object.entries(official)) add({ address, name, source: 'official' });
  return book;
}

export function recents(snapshot: Snapshot, book: Map<string, Recipient>, unit: Unit = 'ORN', lastRecipient?: string) {
  const result = new Map<string, Recipient>();
  // SOL and USDC use the same wallet. Token history can omit the owner of
  // the receiving token account, so also use the last finalized local receipt.
  const entries = unit === 'ORN' ? snapshot.entries
    : (snapshot.otherAssets ?? []).flatMap(asset => asset.unit === 'ORN' ? [] : asset.entries).sort((a, b) => b.time - a.time);
  if (unit !== 'ORN' && lastRecipient && lastRecipient !== snapshot.solanaAddress
    && isSolanaAddress(lastRecipient, snapshot.payment?.approval === 'preview')) {
    result.set(lastRecipient, book.get(lastRecipient) ?? { address: lastRecipient, name: lastRecipient });
  }
  for (const entry of entries) {
    if (entry.direction !== 'sent' || entry.note || entry.kind && entry.kind !== 'payment') continue;
    const address = unit === 'ORN' ? entry.counterparty?.toLowerCase() : entry.counterparty;
    if (!address || result.has(address) || !book.has(address)) continue;
    result.set(address, book.get(address)!);
    if (result.size === 8) break;
  }
  return [...result.values()];
}

export function suggestions(query: string, book: Map<string, Recipient>) {
  const term = query.toLowerCase();
  function rank({ name, address }: Recipient) {
    const lower = name.toLowerCase();
    if (lower.startsWith(term)) return 0;
    if (lower.split(/[\s\-–—_.]+/).some(word => word.startsWith(term))) return 1;
    return query.length >= 4 && address.startsWith(query) ? 2 : 3;
  }
  return [...book.values()].filter(person => rank(person) < 3)
    .sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name)).slice(0, 5);
}

/** Every address the person saved or owns, on any network, and Orien's own. */
export function knownAddresses(snapshot: Snapshot): Known[] {
  const own = [{ address: snapshot.overview.address, solanaAddress: snapshot.solanaAddress, name: snapshot.walletName }, ...snapshot.wallets ?? []];
  return [
    ...Object.entries(snapshot.contacts ?? {}).map(([address, name]) => ({ address, name })),
    ...(snapshot.people ?? []).flatMap(({ name, wallets }) => wallets.flatMap(wallet =>
      [wallet.address, wallet.solana].flatMap(address => address ? [{ address, name }] : []))),
    ...own.flatMap(({ address, solanaAddress, name }) => [address, solanaAddress].flatMap(one => one ? [{ address: one, name }] : [])),
    ...Object.entries(official).map(([address, name]) => ({ address, name })),
  ];
}

/** What was paid from and to this wallet's address for `unit`. SOL, USDC and USDT share one. */
export function pastPayments(snapshot: Snapshot, unit: string): History[] {
  if (unit === 'ORN') return [{ unit, entries: snapshot.entries }];
  return (snapshot.otherAssets ?? []).filter(asset => asset.unit !== 'ORN');
}

/** Marks payments from lookalike addresses in one unit's activity. */
export function flagLookalikes(entries: readonly ActivityEntry[], snapshot: Snapshot, unit: Unit) {
  const others = pastPayments(snapshot, unit).filter(history => history.unit !== unit);
  return markSuspicious(entries, unit, knownAddresses(snapshot), [...others, { unit, entries }]);
}

/** Why `address` can't be paid. A lookalike can, once the person has checked
 * it: then this is the address it could be taken for. */
export function addressProblem(address: string, snapshot: Snapshot, book: Map<string, Recipient>, unit: Unit = 'ORN'): 'invalid' | 'self' | 'reserved' | Known | null {
  if (!isRecipient(address, snapshot.payment?.approval === 'preview', unit)) return 'invalid';
  if (address === sender(snapshot, unit)) return 'self';
  if (unit === 'ORN' && /^(00|01|02|03)\1{31}$/.test(address)) return 'reserved';
  return imitated(address, [...book.values(), ...knownAddresses(snapshot)], pastPayments(snapshot, unit)) ?? null;
}

// Never strip an invalid character into a different, valid payment amount.
export function amountProblem(value: string, unit: Unit = 'ORN') {
  if (!/^(?:(?:\d+|\d{1,3}(?:,\d{3})+)(?:\.\d*)?|\.\d+)$/.test(value)) return 'invalid';
  if ((value.split('.')[1]?.length ?? 0) > (unit === 'USDC' ? 6 : 9)) return 'precision';
  if (!/[1-9]/.test(value)) return 'zero';
  return null;
}

export function stillCurrent(review: Review, snapshot: Snapshot) {
  const state = snapshot.payment;
  if (!state || state.blocked || state.sequence !== review.sequence) return false;
  if (!review.resume) return !state.pending && !!review.balance && review.balance === snapshot.overview.balance;
  return review.resume === state.pending?.digest && review.to === state.pending.to
    && review.amount === state.pending.amount && review.fee === state.pending.fee;
}
