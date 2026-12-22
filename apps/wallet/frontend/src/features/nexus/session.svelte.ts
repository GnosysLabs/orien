import { portal } from '../../platform.ts';
import type { CommunityClient } from '../../services/community.ts';
import type { Place } from './places.ts';
import { Uploads } from './uploads.svelte.ts';
import { defaults, fresh, reached, tiles, type Feeds, type NexusBoard } from './board.ts';

// Drop the retired preview before validating a local board or comparing it with a synced one.
function currentBoard(board: NexusBoard): NexusBoard {
  return { ...board, tiles: board.tiles.filter((tile: string) => tile !== 'village') };
}

type Saved = { revision: number; board: NexusBoard; dirty: boolean };
function restore(key: string): Saved {
  try {
    const saved = JSON.parse(localStorage.getItem(key) ?? 'null') as Saved | null;
    if (saved) saved.board = currentBoard(saved.board);
    if (saved?.board.tiles[0] === 'orn' && saved.board.tiles.every(t => tiles.includes(t))
      && Array.isArray(saved.board.alerts) && Array.isArray(saved.board.clocks)
      && Array.isArray(saved.board.stars) && Array.isArray(saved.board.cities)) return saved;
  } catch { /* Storage may be unavailable. */ }
  return { board: defaults(), revision: 0, dirty: false };
}

// One session per unlocked identity. Only armed price alerts keep polling
// when the page is closed. A failed upload stays local until reconciliation.
export class NexusSession {
  board = $state.raw<NexusBoard>(defaults());
  uploads = new Uploads();
  channels = $derived(this.board.youtube ?? ['UCyzIILxPmYH94f15MBIXHog']);
  // ORIEN Exchange's prices come through the wallet, which the Portal doesn't have.
  source = $derived(portal ? 'xendris' : this.board.orn_source ?? 'xendris');
  feeds = $state.raw<Feeds>({});
  state = $state<'local' | 'loading' | 'synced' | 'pending' | 'conflict'>('local');
  offline = $state(false);
  storageError = $state(false);
  checking = $state(false);
  private revision = 0;
  private dirty = false;
  private saving = false;
  private live = false;
  private key: string;
  private active = false;
  private hidden = () => false;
  private lastAlert = 0;
  private queued?: boolean;
  private retry?: ReturnType<typeof setTimeout>;
  constructor(readonly client: CommunityClient | undefined, readonly viewer: number | undefined, owner: string) {
    this.key = 'nexus-v1-' + (viewer ? 'account-' + viewer : 'wallet-' + owner);
    const saved = restore(this.key);
    this.board = saved.board;
    this.revision = saved.revision;
    this.dirty = saved.dirty;
  }
  watch(hidden: () => boolean) {
    this.live = true;
    this.hidden = hidden;
    const check = () => {
      if ((!this.active || document.hidden) && !hidden() && this.board.alerts.some(a => !a.fired)
          && Date.now() - this.lastAlert > 55000) void this.refresh(true);
    };
    check();
    const timer = setInterval(check, 15000);
    return () => { this.live = false; clearInterval(timer); clearTimeout(this.retry); };
  }
  setActive(active: boolean) {
    this.active = active;
    if (!active) { this.queued = undefined; clearTimeout(this.retry); }
  }
  local<T>(part: string, fallback: T): T {
    try { return JSON.parse(localStorage.getItem(this.key + ':' + part) ?? 'null') ?? fallback; }
    catch { return fallback; }
  }
  store(part: string, value: unknown) {
    try { localStorage.setItem(this.key + ':' + part, JSON.stringify(value)); }
    catch { this.storageError = true; }
  }
  private persist() {
    try {
      localStorage.setItem(this.key, JSON.stringify({ board: this.board, revision: this.revision, dirty: this.dirty }));
      this.storageError = false;
    } catch { this.storageError = true; }
  }
  update(patch: Partial<NexusBoard>) {
    this.board = { ...this.board, ...patch };
    this.dirty = !!this.viewer;
    this.persist();
    if (this.state === 'synced') void this.save();
    else if (this.viewer && this.state === 'local') void this.sync();
  }
  async sync(useCloud = false) {
    if (!this.client || !this.viewer || this.saving || this.state === 'loading') return;
    this.state = 'loading';
    const before = this.board;
    try {
      const remote = await this.client.request(this.viewer, { kind: 'nexus_board' });
      if (!this.live) return;
      if (useCloud && before !== this.board) { this.state = 'conflict'; return; }
      const board = remote.board && currentBoard(remote.board);
      if (!useCloud && this.dirty && remote.revision !== this.revision &&
          JSON.stringify(board) !== JSON.stringify(this.board)) {
        this.state = 'conflict';
        return;
      }
      this.revision = remote.revision;
      if (!this.dirty || useCloud) {
        this.board = board ?? defaults();
        this.dirty = false;
      }
      this.persist();
      this.state = 'synced';
      if (this.dirty) await this.save();
    } catch { this.state = 'local'; }
  }
  private async save() {
    if (!this.client || !this.viewer || this.saving) return;
    this.saving = true;
    this.state = 'pending';
    try {
      while (this.dirty && this.live) {
        const board = this.board;
        const result = await this.client.request(this.viewer, { kind: 'nexus_save', revision: this.revision, board });
        if (!result.saved) { this.state = 'conflict'; return; }
        this.revision = result.revision;
        this.dirty = this.board !== board;
        this.persist();
      }
      this.state = 'synced';
    } catch { this.state = 'local'; }
    finally { this.saving = false; }
  }
  async refresh(alertOnly = false, showMarkets = false) {
    if (!this.live || this.hidden() || !this.client) return;
    if (this.checking) {
      if (!alertOnly) this.queued = showMarkets;
      return;
    }
    const has = (kind: NexusBoard['tiles'][number]) => this.board.tiles.includes(kind);
    const markets = this.source === 'xendris' || alertOnly || showMarkets || has('heatmap') || has('converter') || has('top') || has('watch') || has('alerts') || this.board.alerts.some(a => !a.fired);
    const local = this.local<Place[] | null>('places',null);
    const cities = !alertOnly && has('weather')
      ? this.board.cities.filter(name => !local || local.some(p => p.name === name)) : [];
    const news = !alertOnly && has('crypto');
    if (!markets && !news && !cities.length && this.feeds.cities) return;
    this.checking = true;
    if (markets) this.lastAlert = Date.now();
    try {
      const feeds = await this.client.request(null, { kind: 'nexus', markets, cities, news, directory: !this.feeds.cities });
      if (!this.live || !feeds || this.hidden()) return;
      this.feeds = { ...this.feeds, ...feeds };
      this.offline = false;
      const loading = [feeds.markets, feeds.bitcoin, feeds.ethereum, ...Object.values(feeds.weather ?? {})];
      const waitingForOrn = this.source === 'xendris' && [feeds.xendris, feeds.xendris_trades]
        .some(feed => feed?.loading && !feed.data);
      if (this.active && (waitingForOrn || loading.some(feed => feed?.loading && !feed.data))) {
        clearTimeout(this.retry);
        this.retry = setTimeout(() => void this.refresh(false, showMarkets), 2500);
      }
      if (!fresh(feeds.markets, Date.now())) return;
      const coins = feeds.markets!.data!.coins;
      let changed = false;
      const alerts = this.board.alerts.map(alert => {
        const coin = coins.find(c => reached(alert, c));
        if (!coin) return alert;
        changed = true;
        void this.client!.request(null, { kind: 'nexus_alert', symbol: coin.symbol, above: alert.above, usd: alert.usd }).catch(() => {});
        return { ...alert, fired: true };
      });
      if (changed) this.update({ alerts });
    } catch { this.offline = true; }
    finally {
      this.checking = false;
      const queued = this.queued;
      this.queued = undefined;
      if (this.active && queued !== undefined) void this.refresh(false, queued);
    }
  }
}
