import type { CheckpointInfo, ExplorerRead, Overview } from '../../services/explorer.ts';
import { loadPage, shortAddress } from '../../services/explorer.ts';
import type { WalletManager } from '../../services/management.ts';
import { grouped, toUnits, type Staking, type Stakes } from '../../services/staking.ts';
import { sums, type Held, type Positions } from '../../services/earnings.ts';
import type { Snapshot } from '../../services/wallet.ts';

export interface Named { address: string; name: string | null }

/** What was read last, so opening another wallet or coming back shows the totals at once. */
let kept: { account: Account; wallets: Named[]; positions: Positions } | undefined;
/** The network's figures as last read, the same for everyone. */
let network: { overview: Overview; last?: CheckpointInfo } | undefined;
/** Whose linked wallets are read: null signed out, 'unknown' while that isn't known, undefined where the screen can't tell. */
type Account = number | null | 'unknown' | undefined;

/** What every wallet has staked and the figures the earnings calculator works from, read again with the page. */
export class EarningsSession {
  overview = $state.raw<Overview>();
  last = $state.raw<CheckpointInfo>();
  /** This device's wallets, then those linked to the profile from elsewhere. */
  wallets = $state.raw<Named[]>([]);
  positions = $state.raw<Positions>();
  /** The network's figures are an earlier visit's, until they are read again. */
  old = $state(false);
  /** The network's figures couldn't be read. */
  failed = $state(false);
  /** The linked wallets couldn't be read, so some may be missing. */
  partial = $state(false);
  private loading = false;
  private again = false;
  constructor(private stakes: Stakes, address: string, private read?: ExplorerRead, private manager?: Pick<WalletManager, 'list'>,
    private account: () => Account = () => undefined) {
    if (network) { this.overview = network.overview; this.last = network.last; this.old = true; }
    // Another account's linked wallets are never shown.
    if (kept && (kept.account !== account() || kept.account === 'unknown')) kept = undefined;
    if (kept?.wallets.some(w => w.address === address)) { this.wallets = kept.wallets; this.positions = kept.positions; }
  }

  name = (address: string) => this.wallets.find(w => w.address === address)?.name || shortAddress(address);
  /** The names of the wallets, or of their earnings, that the totals leave out. The open one is read by the page itself. */
  unread = (current: string) => this.wallets.filter(w => this.positions && w.address !== current && !this.positions[w.address]?.earned)
    .map(w => this.name(w.address));
  /** The wallets with something staked or coming back, in the order the wallets are listed. */
  held(): { address: string; held: Held }[] {
    return this.wallets.flatMap(({ address }) => {
      const held = this.positions?.[address];
      return held && (held.behind.length || held.returning.length || BigInt(held.own) > 0n) ? [{ address, held }] : [];
    });
  }
  /** Whether any wallet but the open one has something staked or coming back. */
  others = (current: string) => this.held().some(w => w.address !== current);
  /** What every wallet but the open one has, whose own figures the page reads first; undefined until they are read. */
  rest(current: string) {
    return this.positions && sums(this.wallets.map(w => w.address).filter(address => address !== current), this.positions);
  }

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
      this.overview = overview; this.failed = this.old = false;
      network = { overview, last: this.last };
    } catch { this.failed = true; }
  }

  private async mine(snapshot: Snapshot, now: Staking | undefined) {
    const own = snapshot.overview.address, account = this.account();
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
      else if (now) positions[own] = {
        behind: now.behind.map(b => ({ validator: b.validator, units: String(toUnits(b.amount) ?? 0n) })),
        own: String(toUnits(now.own_stake?.amount ?? '') ?? 0n), earned: '0',
        returning: now.returning.map(r => ({ validator: r.validator, units: String(toUnits(r.amount) ?? 0n), hours: r.hours })),
      };
    } catch {
      // Keep what was read before rather than drop it for one missed read.
      if (this.positions) return;
      positions = Object.fromEntries(wallets.map(w => [w.address, null]));
    }
    this.wallets = wallets; this.positions = positions;
    if (account === this.account() && wallets.every(w => positions[w.address])) kept = { account, wallets, positions };
  }
}

/** Whole ORN from a plain number, grouped as every amount in the app. */
export const ornOf = (amount: number) => grouped(BigInt(Math.round(amount * 1e9)));
