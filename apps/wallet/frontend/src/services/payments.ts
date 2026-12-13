import type { Snapshot } from './wallet.ts';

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
  approval: 'device' | 'touch' | 'password' | 'preview' | 'unavailable';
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
  name?: string;
  wallet_name?: string | null;
  picture?: string | null;
}

// Live windows on the previous desktop build return just a picture filename.
export function recipientProfile(value: RecipientProfile | string | undefined) {
  return typeof value === 'string' ? { picture: value } : value;
}

export type SolanaUnit = 'SOL' | 'USDC';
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
  asset?: SolanaUnit;
  amount: string;
  recipient: string;
  signature: string;
  state: 'pending' | 'confirmed' | 'finalized' | 'failed' | 'expired';
}
export interface Transfers {
  setup(owner: string): Promise<void>;
  quote(owner: string, asset: SolanaUnit, to: string, amount: string | null): Promise<TransferQuote>;
  send(owner: string, id: number): Promise<TransferReceipt>;
  receipt(owner: string): Promise<TransferReceipt | null>;
}

export function isSolanaAddress(address: string, preview = false) {
  return /^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test(address) || (preview && /^sample-sol-[\w-]+$/.test(address));
}

export interface Payments {
  transfers?: Transfers;
  quote(amount: string, balance: string | null): Promise<Quote>;
  submit(owner: string, review: Review, password: string | null, remember: boolean): Promise<Receipt>;
  save(owner: string, address: string, name: string): Promise<void>;
  search?(term: string): Promise<Recipient[]>;
  pictures?(addresses: string[]): Promise<Record<string, RecipientProfile | string>>;
  picture?(name: string): Promise<string>;
}

// Same built-in identities as 1.x. Never award an official badge based on a name.
export const official: Readonly<Record<string, string>> = {
  '74fa1ab82c45ebeed539b03146243ddfc6f0ccb5163f45ea87d21692ba774b7a': 'Orien Verify',
  'a597e2f8dd3e4502ef6c8f7dc6a19e0387598ca33f124d59828a9694f56b7684': 'Orien Referrals',
  'ba3fae1cf412288929f49018874c6c9559bf8eeaac8c1223acfc5cc8d026b8ad': 'Orien Rays',
  'c5020fd3c69c5c275bf47fccc5201518adeadee94697ed0f4f3ab9f60aa1343b': 'Orien Red Envelope',
  '88669a21c16750bfc457e38c4b0adbe45ab7b0d75c7e71613ad44832e09263d6': 'Orien Lucky Wheel',
};

export function addressText(text: string) {
  const value = text.trim().toLowerCase();
  return value.startsWith('orien:') ? value.slice(6).split('?')[0]! : value;
}

export function isRecipient(address: string, preview = false) {
  return /^[0-9a-f]{64}$/i.test(address) || (preview && /^sample-(orn-[\w-]+|[\w-]+-only)$/.test(address));
}

export function destinations(snapshot: Snapshot) {
  const preview = snapshot.payment?.approval === 'preview';
  const book = new Map<string, Recipient>();
  function add(person: Recipient) {
    const address = person.address.toLowerCase();
    if (address !== snapshot.overview.address && isRecipient(address, preview)) book.set(address, { ...person, address });
  }
  for (const [address, name] of Object.entries(snapshot.contacts ?? {})) add({ address, name });
  for (const wallet of snapshot.wallets ?? []) add({ ...wallet, source: 'own' });
  if (!preview) for (const [address, name] of Object.entries(official)) add({ address, name, source: 'official' });
  return book;
}

export function recents(snapshot: Snapshot, book: Map<string, Recipient>) {
  const result = new Map<string, Recipient>();
  for (const entry of snapshot.entries) {
    if (entry.direction !== 'sent' || entry.note || entry.kind && entry.kind !== 'payment') continue;
    const address = entry.counterparty?.toLowerCase();
    if (!address || result.has(address) || !book.has(address)) continue;
    result.set(address, book.get(address)!);
    if (result.size === 8) break;
  }
  return [...result.values()];
}

export function suggestions(query: string, book: Map<string, Recipient>) {
  function rank({ name, address }: Recipient) {
    const lower = name.toLowerCase();
    if (lower.startsWith(query)) return 0;
    if (lower.split(/[\s\-–—_.]+/).some(word => word.startsWith(query))) return 1;
    return query.length >= 4 && address.startsWith(query) ? 2 : 3;
  }
  return [...book.values()].filter(person => rank(person) < 3)
    .sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name)).slice(0, 5);
}

export function addressProblem(address: string, snapshot: Snapshot, book: Map<string, Recipient>) {
  if (!isRecipient(address, snapshot.payment?.approval === 'preview')) return 'invalid';
  if (address === snapshot.overview.address) return 'self';
  if (/^(00|01|02|03)\1{31}$/.test(address)) return 'reserved';
  if (!book.has(address)) {
    for (const place of book.values()) {
      if (place.address.slice(0, 4) === address.slice(0, 4) && place.address.slice(-4) === address.slice(-4)) {
        return place;
      }
    }
  }
  return null;
}

// Never strip an invalid character into a different, valid payment amount.
export function amountProblem(value: string) {
  if (!/^(?:(?:\d+|\d{1,3}(?:,\d{3})+)(?:\.\d*)?|\.\d+)$/.test(value)) return 'invalid';
  if ((value.split('.')[1]?.length ?? 0) > 9) return 'precision';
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
