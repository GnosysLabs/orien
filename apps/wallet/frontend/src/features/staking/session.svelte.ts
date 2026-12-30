import { shortAddress } from '../../services/explorer.ts';
import { directoryRateSet, grouped, toUnits, website, type Behind, type Checked, type Directory, type Listed, type NetValidator, type Staking, type Stakes } from '../../services/staking.ts';
import type { ActivityEntry } from '../../services/wallet.ts';

export interface Who {
  name: string; named: boolean; bio: string; picture: string | null; website: string | null;
  personal: boolean; operator: { name: string; picture?: string | null } | null;
}

export const refreshInterval = 60_000;

let going: { wallet: string; validator: string } | undefined;
/** Remembers what to unstake while the wallet that holds the stake is opened. */
export function unstakeFrom(wallet: string, validator: string) { going = { wallet, validator }; }
/** The validator to unstake from, once, if `wallet` was opened for that. */
export function unstakingFrom(wallet: string): string | undefined {
  const found = going?.wallet === wallet ? going.validator : undefined;
  going = undefined;
  return found;
}

// Validator names and pictures are remembered, in memory and in local storage,
// so a return visit shows them at once instead of a bare address.
const KEY = 'orien.validators.v1';
const remembered: Record<string, Who> = (() => {
  try { return JSON.parse(localStorage.getItem(KEY) || '{}') as Record<string, Who>; } catch { return {}; }
})();
function remember(account: string, who: Who) {
  if (!who.named) return;
  remembered[account] = who;
  try { localStorage.setItem(KEY, JSON.stringify(remembered)); } catch { /* storage is full or off */ }
}

/** This wallet's stake and Orien Network's list of validators. */
export class StakingSession {
  now = $state.raw<Staking>();
  dir = $state.raw<Directory>();
  problem = $state('');
  dirProblem = $state('');
  loading = $state(false);
  /** What shows was read on an earlier visit, over a minute ago: to look at, never to act on, until it is read again. */
  old = $state(false);
  oldDir = $state(false);
  /** Whether this wallet can add to its own validator's stake, how much more helps, and what that validator says about itself. */
  more = $state.raw<Checked>();
  /** Why that isn't known. */
  moreProblem = $state('');
  private asked = 0;
  private nowAt = 0;
  private dirAt = 0;
  constructor(readonly stakes: Stakes, private entries: () => readonly ActivityEntry[], private address: string) {}

  // Keep recent results visible during a return visit and reuse any pending reads.
  open() {
    if (this.loading) return;
    const cutoff = Date.now() - refreshInterval;
    if (this.nowAt < cutoff) { this.old = !!this.now; this.more = undefined; }
    if (this.dirAt < cutoff) this.oldDir = !!this.dir;
    this.problem = this.dirProblem = '';
    void this.load();
  }

  async load() {
    if (this.loading) return;
    this.loading = true;
    // Each read lands on its own, so a slow one never holds the other back.
    const mine = this.stakes.now().then(
      value => { this.now = value; this.nowAt = Date.now(); this.old = false; this.problem = ''; },
      reason => { if (!this.now || this.old) this.problem = message(reason); });
    const list = this.stakes.validators().then(
      value => {
        this.dir = value; this.dirAt = Date.now(); this.oldDir = false; this.dirProblem = '';
        for (const v of value.validators) remember(v.account, this.who(v.account));
      },
      reason => { this.dirProblem = message(reason); });
    await Promise.allSettled([mine, list]);
    this.loading = false;
  }

  /** Asks this wallet's own validator, if it runs one, whether more can be staked on it: before anyone types an amount. */
  async askMore() {
    const mine = ++this.asked;
    if (this.old || (!this.now?.own_stake && !this.now?.own)) { this.more = undefined; this.moreProblem = ''; return; }
    try {
      const found = await this.stakes.check({ action: 'add' });
      if (mine === this.asked) { this.more = found; this.moreProblem = ''; }
    } catch (error) {
      if (mine === this.asked) { this.more = undefined; this.moreProblem = message(error); }
    }
  }

  listed = (account: string): Listed | undefined => this.dir?.validators.find(v => v.account === account);
  net = (account: string): NetValidator | undefined => this.now?.validators.find(v => v.account === account);
  behind = (account: string): Behind | undefined => this.now?.behind.find(b => b.validator === account);

  /**
   * How much more ORN behind a validator would earn in full, in units. The
   * network's own figure is of the last checkpoint and Orien Network's counts
   * this hour's stakes, so the smaller of the two is the one to promise.
   */
  room(account: string): bigint | undefined {
    const listed = this.listed(account)?.room, net = toUnits(this.net(account)?.room ?? '');
    const known = [listed ? BigInt(listed) : null, net].filter(room => room !== null);
    return known.length ? known.reduce((least, room) => room < least ? room : least) : undefined;
  }

  /** Why `amount` units more can't go behind a validator: it is full, or has less room than that. */
  crowded(account: string, amount: bigint): { full: true } | { full: false; room: string } | null {
    const room = this.room(account);
    if (room === undefined || amount <= room) return null;
    return room === 0n ? { full: true } : { full: false, room: grouped(room - room % 1_000_000_000n) };
  }

  rateSet(account: string): boolean | null {
    const listed = directoryRateSet(this.listed(account));
    const own = this.now?.address === account ? this.now.rate_set : null;
    if (listed || own) return true;
    const net = this.net(account);
    if (this.now?.agreed && net && Number(net.commission) < Number(this.now.most_commission)) return true;
    return own ?? listed;
  }

  /** The commission in force: Orien Network's list counts one set since the last checkpoint. */
  rate(account: string): string | null {
    const listed = this.listed(account);
    if (listed?.commission_set) return listed.commission_percent;
    return this.net(account)?.commission ?? null;
  }

  /** True while a validator's name and picture are still on their way and none is remembered. */
  waiting(account: string): boolean {
    return !this.dir && !this.dirProblem && !this.listed(account) && !remembered[account];
  }

  who(account: string): Who {
    const listed = this.listed(account);
    if (!listed && remembered[account]) return remembered[account];
    const page = listed?.profile;
    const found: Who = {
      name: page?.name || shortAddress(account), named: !!page?.name, bio: page?.bio || '', picture: page?.picture ?? null,
      website: website(listed), personal: !!page?.name && !listed?.own_page,
      operator: listed?.own_page && listed.operator?.name
        ? { name: listed.operator.name, picture: listed.operator.picture } : null,
    };
    return found;
  }

  /**
   * What this wallet's staking earned: shares of fees and new ORN from behind
   * `account`, or from behind every validator. A validator's own wallet also
   * earns as the validator, with no one named.
   */
  earned(account?: string): bigint {
    const runs = !!(this.now?.own || this.now?.own_stake);
    let sum = 0n;
    for (const entry of this.entries()) {
      if (entry.direction !== 'received' || entry.kind !== 'fees') continue;
      const from = entry.counterparty || (runs ? this.address : null);
      if (!from || (account && from !== account)) continue;
      sum += toUnits(entry.amount) ?? 0n;
    }
    return sum;
  }
}

export function message(error: unknown): string {
  return typeof error === 'string' ? error : error instanceof Error ? error.message : 'Something went wrong.';
}
