import { anyNew, latestKeys, newKeys, openOrders, ordersEvery, ordersPath, remember, type OpenOrder } from '../../services/newOrders.ts';
import { Poller, type OrienExchange } from '../../services/exchange.ts';

const KEY = 'exchange-orders-seen';
const DAY = 86_400;

/** The dot beside Exchange: on until the Exchange is first opened on this device, then whenever someone places an order.
 *  While the Exchange is open, the orders it stood for are marked in the book, and those placed meanwhile. */
export class NewOrders {
  private orders = $state.raw<OpenOrder[]>();
  /** Undefined until the Exchange was opened here once. */
  private seen = $state.raw<ReadonlySet<string>>();
  private watching = false;
  /** The next read counts as seen: the Exchange is open, or was a moment ago. */
  private catchUp = $state(false);
  /** What was seen before this visit to the Exchange, or on a first visit, since when (in seconds) orders count as new. Undefined while away. */
  private before = $state.raw<ReadonlySet<string> | number>();
  /** Opened, but no order was ever read here: there is nothing yet to tell new ones from. */
  private blank = false;
  /** Orders of the book already looked up. */
  private asked = new Set<string>();

  constructor() {
    try {
      const saved: unknown = JSON.parse(localStorage.getItem(KEY) ?? 'null');
      // Opened once, but closed again before any order was read: the first read is the start.
      if (saved === 'opened') { this.seen = new Set(); this.catchUp = this.blank = true; }
      else if (Array.isArray(saved)) this.seen = new Set(saved.filter(key => typeof key === 'string'));
    } catch { /* Optional */ }
  }

  has(viewer?: number | null) {
    return !this.seen || (!this.catchUp && anyNew(this.orders ?? [], this.seen, viewer));
  }

  /** The orders to mark in the book, by side and number ('sell12'). */
  marked(viewer?: number | null): ReadonlySet<string> {
    const orders = this.orders ?? [], before = this.before;
    if (before === undefined) return new Set();
    return typeof before === 'number' ? latestKeys(orders, before, viewer) : newKeys(orders, before, viewer);
  }

  /** The orders the book shows now: one not known here is looked up at once, so its mark doesn't come a minute late. */
  listed(keys: string[]) {
    if (!this.orders) return;
    const known = new Set(this.orders.map(o => o.key));
    const unknown = keys.filter(key => !known.has(key) && !this.asked.has(key));
    if (!unknown.length) return;
    for (const key of unknown) this.asked.add(key);
    this.again();
  }

  watch(market: OrienExchange) {
    const poller = new Poller(async () => {
      const orders = openOrders(await market.market(ordersPath));
      if (!orders) return;
      if (this.catchUp) { this.see(orders); this.catchUp = this.watching; }
      this.orders = orders;
    }, ordersEvery, () => document.hidden);
    this.again = () => { void poller.tick(); };
    poller.start();
    document.addEventListener('visibilitychange', this.again);
    return () => { poller.stop(); document.removeEventListener('visibilitychange', this.again); };
  }
  private again = () => {};

  /** While the Exchange is open every order is seen; one more read on leaving takes in the last ones it showed. */
  visit() {
    this.watching = this.catchUp = true;
    this.before = this.blank || !this.seen ? Date.now() / 1000 - DAY : this.seen;
    this.see(this.orders);
    this.again();
    return () => { this.watching = false; this.before = undefined; this.asked.clear(); this.again(); };
  }

  private see(orders?: OpenOrder[]) {
    this.blank = !orders && (this.blank || !this.seen);
    this.seen = remember(this.seen ?? new Set(), orders ?? []);
    try { localStorage.setItem(KEY, JSON.stringify(orders || this.seen.size ? [...this.seen] : 'opened')); } catch { /* In-memory only. */ }
  }
}
