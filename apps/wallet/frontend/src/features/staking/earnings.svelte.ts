import type { CheckpointInfo, ExplorerRead, Overview } from '../../services/explorer.ts';
import { loadPage } from '../../services/explorer.ts';
import type { WalletManager } from '../../services/management.ts';
import { grouped, toUnits, type Staking, type Stakes } from '../../services/staking.ts';
import type { Positions } from '../../services/earnings.ts';
import type { Snapshot } from '../../services/wallet.ts';

export interface Named { address: string; name: string | null }

/** The figures the earnings calculator works from, read again with the page. */
export class EarningsSession {
  overview = $state.raw<Overview>();
  last = $state.raw<CheckpointInfo>();
  /** This device's wallets, then those linked to the profile from elsewhere. */
  wallets = $state.raw<Named[]>([]);
  positions = $state.raw<Positions>();
  /** The network's figures couldn't be read. */
  failed = $state(false);
  /** The linked wallets couldn't be read, so some may be missing. */
  partial = $state(false);
  private loading = false;
  private again = false;
  constructor(private stakes: Stakes, private read?: ExplorerRead, private manager?: Pick<WalletManager, 'list'>) {}

  async load(snapshot: Snapshot, now: Staking | undefined) {
    if (this.loading) { this.again = true; return; }
    this.loading = true;
    await Promise.all([this.network(), this.mine(snapshot, now)]);
    this.loading = false;
    if (this.again) { this.again = false; await this.load(snapshot, now); }
  }

  private async network() {
    if (!this.read) { this.failed = true; return; }
    try {
      const overview = await loadPage(this.read, { kind: 'overview' });
      const epoch = overview.epoch - 1;
      // What the last hour really paid; the calculator does without it.
      if (this.last?.checkpoint.epoch !== epoch) {
        this.last = await loadPage(this.read, { kind: 'checkpoint', epoch }).catch(() => undefined);
      }
      this.overview = overview; this.failed = false;
    } catch { this.failed = true; }
  }

  private async mine(snapshot: Snapshot, now: Staking | undefined) {
    const own = snapshot.overview.address;
    const found = new Map<string, string | null>([[own, snapshot.walletName ?? null]]);
    for (const w of snapshot.wallets ?? []) found.set(w.address, w.name);
    try {
      const links = await this.manager?.list();
      for (const w of links?.wallets ?? []) if (w.verified && !found.has(w.address)) found.set(w.address, w.name ?? null);
      this.partial = false;
    } catch (error) { this.partial = error !== 'signed-out'; }
    const wallets = [...found].map(([address, name]) => ({ address, name }));
    let positions: Positions = {};
    try {
      if (this.stakes.positions) positions = await this.stakes.positions(wallets.map(w => w.address));
      else if (now) positions[own] = now.behind.map(b => ({ validator: b.validator, units: String(toUnits(b.amount) ?? 0n) }));
    } catch {
      // Keep what was read before rather than drop it for one missed read.
      if (this.positions) return;
      positions = Object.fromEntries(wallets.map(w => [w.address, null]));
    }
    this.wallets = wallets; this.positions = positions;
  }
}

/** Whole ORN from a plain number, grouped as every amount in the app. */
export const ornOf = (amount: number) => grouped(BigInt(Math.round(amount * 1e9)));
