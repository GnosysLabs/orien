import type { Overview } from './explorer.ts';
import type { CrewList, CrewPage } from './community.ts';
import type { FeedShown } from '../features/community/feed.svelte.ts';
import type { MessagesShown } from '../features/messages/model.ts';

/** The open wallet and the signed-in account: null signed out, undefined while not known yet. */
export interface Whose { wallet: string; account: number | null | undefined }
interface Pages {
  explorer: Overview;
  crew: { page: CrewPage | null; list: CrewList | null };
  community: FeedShown;
  messages: MessagesShown;
}

/**
 * What each page showed when it was left, so coming back draws it at once
 * while the page reads again. One answer a page, in memory only, and only for
 * the wallet and account it was read for: anyone else never gets it.
 */
export class LastShown {
  private whose?: Whose;
  private pages: Partial<Pages> = {};
  readonly now: () => Whose;
  constructor(now: () => Whose) { this.now = now; }

  get<K extends keyof Pages>(page: K): Pages[K] | undefined {
    this.check();
    return this.pages[page];
  }

  /** `whose` is who it was read for. Nothing is kept once another wallet or account is open. */
  put<K extends keyof Pages>(page: K, shown: Pages[K], whose: Whose) {
    const now = this.check();
    if (now.account !== undefined && whose.wallet === now.wallet && whose.account === now.account) this.pages[page] = shown;
  }

  /** Lets go of what was read for another wallet or account. */
  check() {
    const now = this.now();
    if (this.whose?.wallet !== now.wallet || this.whose.account !== now.account) this.drop();
    return this.whose = now;
  }

  drop() { this.pages = {}; }
}
