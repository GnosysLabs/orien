import { shortAddress } from '../../services/explorer.ts';
import { toUnits, website, type Behind, type Directory, type Listed, type NetValidator, type Staking, type Stakes } from '../../services/staking.ts';
import type { ActivityEntry } from '../../services/wallet.ts';

export interface Who {
  name: string; named: boolean; bio: string; picture: string | null; operator: string | null; website: string | null;
}

/** What the Staking screens know: this wallet's stake and Orien Network's list of validators. */
export class StakingSession {
  now = $state.raw<Staking>();
  dir = $state.raw<Directory>();
  problem = $state('');
  dirProblem = $state('');
  loading = $state(false);
  constructor(readonly stakes: Stakes, private entries: () => readonly ActivityEntry[], private address: () => string) {}

  async load() {
    if (this.loading) return;
    this.loading = true;
    const [now, dir] = await Promise.allSettled([this.stakes.now(), this.stakes.validators()]);
    this.loading = false;
    if (now.status === 'fulfilled') { this.now = now.value; this.problem = ''; }
    else if (!this.now) this.problem = message(now.reason);
    if (dir.status === 'fulfilled') { this.dir = dir.value; this.dirProblem = ''; }
    else this.dirProblem = message(dir.reason);
  }

  listed = (account: string): Listed | undefined => this.dir?.validators.find(v => v.account === account);
  net = (account: string): NetValidator | undefined => this.now?.validators.find(v => v.account === account);
  behind = (account: string): Behind | undefined => this.now?.behind.find(b => b.validator === account);

  /** The commission in force: Orien Network's list counts one set since the last checkpoint. */
  rate(account: string): string | null {
    const listed = this.listed(account);
    if (listed?.commission_set) return listed.commission_percent;
    return this.net(account)?.commission ?? null;
  }

  who(account: string): Who {
    const listed = this.listed(account);
    const page = listed?.profile;
    return {
      name: page?.name || shortAddress(account), named: !!page?.name, bio: page?.bio || '', picture: page?.picture ?? null,
      operator: listed?.own_page ? listed.operator?.name ?? null : null, website: website(listed),
    };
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
      const from = entry.counterparty || (runs ? this.address() : null);
      if (!from || (account && from !== account)) continue;
      sum += toUnits(entry.amount) ?? 0n;
    }
    return sum;
  }
}

export function message(error: unknown): string {
  return typeof error === 'string' ? error : error instanceof Error ? error.message : 'Something went wrong.';
}
