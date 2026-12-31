import type { PortfolioClient } from './portfolio.ts';
import type { AppsClient } from './apps.ts';
import type { CommunityClient } from './community.ts';
import type { Messenger } from './messages.ts';
import type { ExplorerRead } from './explorer.ts';
import type { Miner } from './miner.ts';
import type { Payments, PaymentState } from './payments.ts';
import type { Stakes } from './staking.ts';
import type { OrienExchange, Sellable } from './exchange.ts';
import type { WalletManager } from './management.ts';
import type { SettingsService } from './settings.ts';

// Subset of Overview and ActivityView in apps/wallet/src/lib.rs. Amounts
// arrive formatted by Rust, with grouping and up to nine decimal places.
export interface Overview {
  address: string;
  balance: string | null;
  staked: string | null;
  answered: number;
  validators: number;
  epoch: number;
  quorum: boolean;
  offline?: boolean;
}

export interface ActivityEntry {
  // Optional display metadata. Never infer finality or totals from an amount.
  name?: string;
  total?: string;
  reference?: string;
  finalized?: boolean;
  confirmed?: boolean;
  direction: 'sent' | 'received';
  kind: 'payment' | 'claim' | 'refund' | 'fees' | 'mining' | 'unstaked' | null;
  amount: string;
  fee: string | null;
  counterparty: string | null;
  time: number;
  /** A staking order; ORN locked in a sell order ('sell') or sold into a buy order ('sold'); SOL
   *  that paid for ORN on the Exchange ('buy') or came from it ('exchange'); staking done on another
   *  device: coins staked ('staked-elsewhere'), or only a fee paid ('staking-elsewhere'). */
  note: 'staked' | 'unstake' | 'commission' | 'staked-elsewhere' | 'staking-elsewhere' | 'sell' | 'sold' | 'buy' | 'exchange' | null;
}

export type Unit = 'ORN' | 'SOL' | 'USDC';

export interface Asset {
  unit: Unit;
  incomplete?: boolean;
  next?: string | null;
  /** Still being read: show a loader, not old or empty activity. */
  loading?: boolean;
  notice?: string;
  balance: string | null;
  entries: readonly ActivityEntry[];
}

export interface WalletSummary {
  address: string;
  name: string;
  icon?: string | null;
  shared?: boolean;
  solanaAddress?: string | null;
}

export interface Exchange {
  id: string;
  name: string;
  about: string;
  logo: string;
  pairs: { pair: string }[];
}

export interface WalletControls {
  portfolio?: PortfolioClient;
  exchanges?: {
    list(): Promise<Exchange[]>;
    open(id: string): Promise<void>;
    /** Orien's own exchange, when this build and wallet can reach it. */
    orien?: OrienExchange;
  };
  /** What the wallet has free and in sell orders, also where there is no Exchange page (the iPhone). */
  sellable?(): Promise<Sellable>;
  apps?: AppsClient;
  community?: CommunityClient;
  miner?: Miner;
  payments?: Payments;
  explore?: ExplorerRead;
  messages?: Messenger;
  staking?: Stakes;
  settings?: SettingsService;
  manager?: WalletManager;
  choose(address: string): void;
  balances(): Promise<Record<string, string>>;
}

// An Orien Network member saved as a contact, with the wallets their profile
// listed. Each of those addresses is in `contacts` too, under their name.
export interface ContactPerson {
  id: number;
  name: string;
  wallets: readonly { address: string; name?: string | null; solana?: string | null }[];
}

export interface Snapshot {
  payment?: PaymentState;
  contacts?: Readonly<Record<string, string>>;
  people?: readonly ContactPerson[];
  wallets?: readonly WalletSummary[];
  solanaAddress?: string | null;
  walletName?: string;
  otherAssets?: readonly Asset[];
  hashrate?: string;
  /** The first network read of this wallet is still on its way: entries are
   *  the copy saved last time and the balance isn't known yet. */
  loading?: boolean;
  overview: Overview;
  entries: readonly ActivityEntry[];
}

export type WalletState =
  | { status: 'loading' | 'unavailable' }
  | { status: 'ready'; snapshot: Snapshot };

export interface WalletSource {
  controls?: WalletControls;
  read(): Promise<Snapshot>;
  onSwitch(invalidate: () => void): Promise<() => void>;
}

// Subscribe before reading. Forget the old account synchronously on a switch,
// even if a previous read or the subscription itself is still in flight.
export function observeWallet(source: WalletSource, publish: (state: WalletState) => void) {
  let disposed = false;
  let generation = 0;
  let unsubscribe: (() => void) | undefined;

  let registering = false;

  async function read(invalidate: boolean) {
    if (disposed) return;
    const request = ++generation;
    if (invalidate) publish({ status: 'loading' });
    try {
      const snapshot = await source.read();
      if (request === generation && !disposed) publish({ status: 'ready', snapshot });
    } catch {
      if (request === generation && !disposed) publish({ status: 'unavailable' });
    }
  }

  async function refresh() {
    if (disposed || registering) return;
    // Leave the current view mounted during routine refreshes. Account
    // switches, on the other hand, must clear it before starting a new read.
    if (unsubscribe) return read(false);
    registering = true;
    publish({ status: 'loading' });
    try {
      const stop = await source.onSwitch(() => void read(true));
      if (disposed) return stop();
      unsubscribe = stop;
    } catch {
      if (!disposed) publish({ status: 'unavailable' });
      return;
    } finally {
      registering = false;
    }
    await read(false);
  }

  void refresh();
  return {
    refresh,
    dispose() {
      if (disposed) return;
      disposed = true;
      unsubscribe?.();
    },
  };
}
