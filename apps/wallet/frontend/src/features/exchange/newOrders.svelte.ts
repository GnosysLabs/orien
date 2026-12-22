import { anyNew, openOrders, ordersEvery, ordersPath, remember, type OpenOrder } from '../../services/newOrders.ts';
import { Poller, type OrienExchange } from '../../services/exchange.ts';

const KEY = 'exchange-orders-seen';

/** The dot beside Exchange: on until the Exchange is first opened on this device, then whenever someone places an order. */
export class NewOrders {
  private orders = $state.raw<OpenOrder[]>();
  /** Undefined until the Exchange was opened here once. */
  private seen = $state.raw<ReadonlySet<string>>();
  private watching = false;
  /** The next read counts as seen: the Exchange is open, or was a moment ago. */
  private catchUp = $state(false);

  constructor() {
    try {
      const saved: unknown = JSON.parse(localStorage.getItem(KEY) ?? 'null');
      // Opened once, but closed again before any order was read: the first read is the start.
      if (saved === 'opened') { this.seen = new Set(); this.catchUp = true; }
      else if (Array.isArray(saved)) this.seen = new Set(saved.filter(key => typeof key === 'string'));
    } catch { /* Optional */ }
  }

  has(viewer?: number | null) {
    return !this.seen || (!this.catchUp && anyNew(this.orders ?? [], this.seen, viewer));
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
    this.see(this.orders);
    this.again();
    return () => { this.watching = false; this.again(); };
  }

  private see(orders?: OpenOrder[]) {
    this.seen = remember(this.seen ?? new Set(), orders ?? []);
    try { localStorage.setItem(KEY, JSON.stringify(orders || this.seen.size ? [...this.seen] : 'opened')); } catch { /* In-memory only. */ }
  }
}
