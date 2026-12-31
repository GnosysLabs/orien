import { SvelteMap } from 'svelte/reactivity';
import type { ExplorerRead } from '../../services/explorer.ts';
import type { Directory } from '../../services/staking.ts';
import { official, type RecipientProfile } from '../../services/payments.ts';

export type WalletName =
  | { text: string; kind: 'official' | 'nickname' }
  | { text: string; kind: 'validator'; picture?: string | null }
  | { text: string; kind: 'network'; owner: string; picture?: string | null };
type Lookup = {
  profiles?: Record<string, RecipientProfile>;
  nicknames?: Record<string, string>;
};

// One cache per open Explorer. Only request addresses from the displayed page.
export class ExplorerNames {
  readonly byAddress = new SvelteMap<string, WalletName>();
  private checked = new Map<string, number>();
  private read: ExplorerRead;
  private validators = new SvelteMap<string, WalletName>();
  private directory?: () => Promise<Directory> | undefined;
  private listed = 0;

  constructor(read: ExplorerRead, directory?: () => Promise<Directory> | undefined) {
    this.read = read;
    this.directory = directory;
  }

  // The validator an account runs, by its own page's name and logo: not the
  // profile of the person behind it.
  validator(address: string) {
    return this.validators.get(address.toLowerCase());
  }

  lookupValidators() {
    const now = Date.now();
    if (now < this.listed) return;
    this.listed = now + 60_000;
    void this.directory?.()?.then(({ validators }) => {
      for (const { account, profile } of validators) {
        if (profile?.name) this.validators.set(account.toLowerCase(), { kind: 'validator', text: profile.name, picture: profile.picture });
      }
    }).catch(() => { this.listed = 0; });
  }

  get(address: string) {
    return this.byAddress.get(address.toLowerCase());
  }

  lookup(wallets: (string | null)[]) {
    const now = Date.now();
    const pending: string[] = [];
    for (const wallet of wallets) {
      if (!wallet) continue;
      const address = wallet.toLowerCase();
      if ((this.checked.get(address) ?? 0) > now) continue;
      const system = official[address];
      if (typeof system === 'string') {
        this.byAddress.set(address, { kind: 'official', text: system });
        this.checked.set(address, Infinity);
        continue;
      }
      this.checked.set(address, now + 300_000);
      pending.push(address);
    }
    for (let i = 0; i < pending.length; i += 100) {
      void this.resolve(pending.slice(i, i + 100));
    }
  }

  private async resolve(addresses: string[]) {
    try {
      const { profiles, nicknames } = await this.read({ kind: 'names', addresses }) as Lookup;
      for (const address of addresses) {
        const profile = profiles?.[address];
        const nickname = nicknames?.[address];
        if (typeof profile?.name === 'string' && profile.name.trim()) {
          const wallet = typeof profile.wallet_name === 'string' ? profile.wallet_name.trim() : '';
          const text = wallet ? profile.name + ' – ' + wallet : profile.name;
          // The account name alone seeds its Bottts avatar, even on a named sub-wallet.
          this.byAddress.set(address, { kind: 'network', text, owner: profile.name, picture: profile.picture });
        } else if (typeof nickname === 'string' && nickname.trim()) {
          this.byAddress.set(address, { kind: 'nickname', text: nickname });
        } else this.byAddress.delete(address);
      }
    } catch {
      // A failed lookup must not block the ledger or erase already loaded names.
      for (const address of addresses) this.checked.delete(address);
    }
  }
}
