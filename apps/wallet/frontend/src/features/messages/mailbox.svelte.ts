import { createContext } from 'svelte';
import { GifCache } from '../../services/gifs.ts';
import type { Snapshot, WalletControls } from '../../services/wallet.ts';
import type { Action, Draft, Messenger, Notice, Person, Status } from '../../services/messages.ts';
import type { Outgoing } from './model.ts';
import type { OutboxView } from './outbox.ts';
import type { LastShown } from '../../services/lastShown.ts';

export type MessageTarget = { address: string } | { person: Person } | { conversation: number } | { group: number } | { room: number } | { pet: true };
export const [useMessages, provideMessages] = createContext<{
  enabled: () => boolean; open: (target: MessageTarget) => void; mailbox: Mailbox;
  wallet: () => { snapshot: Snapshot; payments?: WalletControls['payments'] };
  refreshWallet: () => Promise<void> | undefined;
}>();

// One unlocked workspace, including visits to other pages. Only read position
// and mute preference persist. Never serialize drafts, pictures or chat text.
export class Mailbox {
  viewer = $state<number | null>();
  /** What the pages showed last. Messages is where a change of account is often noticed first. */
  readonly last?: LastShown;
  constructor(last?: LastShown) { this.last = last; }
  gifs = new GifCache();
  read = $state(0);
  muted = $state(false);
  /** Where the reader stopped while catching up on the group chat, before reaching the newest. */
  place?: number;
  unread = $state(false);
  drafts = $state<Record<string, Draft>>({});
  /** Messages sent but not yet in their chat, by chat: shown at once, in order. */
  outbox = $state<Record<string, Outgoing[]>>({});
  /** The chats whose outbox is being sent, on Messages or away from it. `stop` starts a new set. */
  flushing = new Set<string>();
  /** The Messages page, while it's open. */
  view?: OutboxView;
  // Keep the receipt across dialog closes and tab changes. A retry can
  // only post the original chat action, never request a second payment.
  envelopes = $state<Record<string, Extract<Action, { kind: 'gift' }>>>({});
  funding = $state(false);
  target?: MessageTarget;
  notice = $state.raw<Notice>();
  latest = $state.raw<Notice>();
  private heard?: number;
  private revision = 0;
  private nextPreview = 0;

  async waitForPreview() {
    // Share the budget across quick exits from and returns to Messages.
    const now = performance.now();
    this.nextPreview = Math.max(now, this.nextPreview) + 400;
    await new Promise(resolve => setTimeout(resolve, this.nextPreview - now));
  }

  private key() { return 'orien-messages-v2-' + (this.viewer ?? 'guest'); }

  account(viewer: number | null | undefined) {
    if (viewer === this.viewer) return;
    if (this.viewer !== undefined) this.last?.drop();
    this.viewer = viewer;
    this.gifs = new GifCache();
    this.unread = this.muted = false;
    this.read = 0;
    this.place = undefined;
    this.drafts = {};
    this.outbox = {};
    this.stop();
    this.envelopes = {};
    this.latest = this.notice = undefined;
    this.heard = undefined;
    if (viewer === undefined) return;
    try {
      const saved = JSON.parse(localStorage.getItem(this.key()) ?? '{}');
      if (Number.isSafeInteger(saved.read) && saved.read > 0) this.read = saved.read;
      this.muted = saved.muted === true;
      if (Number.isSafeInteger(saved.place) && saved.place > 0) this.place = saved.place;
      if (Number.isSafeInteger(saved.heard)) this.heard = saved.heard;
    } catch { /* Optional on private browsers. */ }
  }

  /** Nothing more of the outbox goes out: another account's now, or the wallet locked. */
  stop() { this.flushing = new Set(); }

  save(read: number, muted = this.muted) {
    if (read <= this.read && muted === this.muted) return;
    this.read = Math.max(this.read, read);
    this.muted = muted;
    this.persist();
  }

  keep(place?: number) {
    if (place === this.place) return;
    this.place = place;
    this.persist();
  }

  private persist() {
    try {
      localStorage.setItem(this.key(), JSON.stringify({ read: this.read, muted: this.muted, heard: this.heard, place: this.place }));
    } catch { /* In-memory only. */ }
  }

  notify(latest?: Notice, active?: number) {
    this.latest = latest;
    if (!latest || latest.conversation === active) this.notice = undefined;
    if (this.heard != null && (!latest || latest.message <= this.heard)) return;
    if (this.heard != null && latest && latest.conversation !== active) this.notice = latest;
    this.heard = latest?.message ?? 0;
    this.persist();
  }

  update(status: Status) {
    this.account(status.me);
    this.save(status.roomRead);
    this.notify(status.notice);
    this.unread = !!status.me && (status.privateUnread > 0 ||
      (!this.muted && !status.mine && (status.latest ?? 0) > this.read));
  }

  watch(client: Messenger) {
    const id = ++this.revision;
    let busy = false;
    const poll = async () => {
      if (busy || document.hidden) return;
      busy = true;
      try {
        const status = await client.status();
        if (id === this.revision) this.update(status);
      } catch (error) {
        if (id === this.revision && ['locked','signed-out','account-changed'].includes(String(error))) this.account(undefined);
      } finally { busy = false; }
    };
    void poll();
    const timer = setInterval(poll, 30_000);
    return () => { this.revision++; clearInterval(timer); };
  }
}
