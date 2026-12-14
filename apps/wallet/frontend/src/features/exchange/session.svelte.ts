import { errorText, Poller, recheckDelay, type Book, type Mine, type OrienExchange, type Order } from '../../services/exchange.ts';
import { isFrame, isMoney, mergeTrades, parseRates, parseSales, parseTrades, type Frame, type Money, type Rates, type Sale, type Trade } from '../../services/market.ts';

const saved = (key: string) => { try { return localStorage.getItem(key); } catch { return null; } };
const save = (key: string, value: string) => { try { localStorage.setItem(key, value); } catch { /* not kept */ } };

/** What the Orien Exchange screen knows: the order book, the market's prices and trades, and this wallet's orders. */
export class ExchangeSession {
  book = $state.raw<Book>();
  mine = $state.raw<Mine>();
  /** Sell offers the market lists; shown, not taken. */
  sales = $state.raw<Sale[]>([]);
  /** SOL's price in each currency the market knows. */
  rates = $state.raw<Rates>({});
  /** Finished trades, newest first. */
  trades = $state.raw<Trade[]>([]);
  /** Whether older trades can still be asked for. */
  more = $state(false);
  /** Whether the market has answered at all. */
  marketKnown = $state(false);
  /** SOL the wallet found and returned by itself; shown once until dismissed. */
  recovered = $state.raw<{ sol: string; to: string }>();
  problem = $state('');
  loading = $state(false);
  /** The order whose page is open. */
  paying = $state<string>();
  /** The money prices are shown in, and the chart's candle length, kept on this device. */
  money = $state<Money>(isMoney(saved('ex-cur')) ? saved('ex-cur') as Money : 'usd');
  frame = $state<Frame>(isFrame(saved('ex-chart-tf')) ? saved('ex-chart-tf') as Frame : '1h');
  private poller: Poller;
  constructor(readonly service: OrienExchange) {
    this.poller = new Poller(() => this.read(), undefined, () => document.hidden);
  }

  setMoney(money: Money) { this.money = money; save('ex-cur', money); }
  setFrame(frame: Frame) { this.frame = frame; save('ex-chart-tf', frame); }
  dismissRecovered() { this.recovered = undefined; }
  private quick: ReturnType<typeof setInterval> | undefined;
  private again = () => { void this.poller.tick(); };
  start() {
    this.poller.start();
    // Signing in happens elsewhere in the app: look again on coming back, and quickly while signed out.
    window.addEventListener('focus', this.again);
    document.addEventListener('visibilitychange', this.again);
    this.quick = setInterval(() => { if (recheckDelay(this.signedIn) !== null) this.again(); }, 3_000);
  }
  stop() {
    this.poller.stop();
    window.removeEventListener('focus', this.again);
    document.removeEventListener('visibilitychange', this.again);
    if (this.quick) clearInterval(this.quick);
    this.quick = undefined;
  }
  /** One read now, unless one is already running. */
  refresh() { return this.poller.tick(); }

  // Orders first: reading them also moves each one along in the background.
  private async read() {
    this.loading = true;
    try {
      const [mine, book, sales, history] = await Promise.allSettled([
        this.service.mine(), this.service.book(),
        this.service.market('swaps?coins=sol&sides=sell'), this.service.market('swaps/history'),
      ]);
      if (mine.status === 'fulfilled') { this.mine = mine.value; if (mine.value.recovered) this.recovered = mine.value.recovered; }
      if (book.status === 'fulfilled') this.book = book.value;
      const usd = book.status === 'fulfilled' ? book.value.solUsd : null;
      if (sales.status === 'fulfilled') {
        const page = sales.value as { offers?: unknown; solana?: unknown } | null;
        this.sales = parseSales(page?.offers);
        this.rates = parseRates(page?.solana, usd);
        this.marketKnown = true;
      } else if (usd) this.rates = parseRates(null, usd);
      if (history.status === 'fulfilled') {
        const page = history.value as { swaps?: unknown; more?: unknown } | null;
        const fresh = parseTrades(page?.swaps);
        const first = !this.trades.length;
        this.trades = mergeTrades(this.trades, fresh);
        if (first) this.more = !!page?.more;
      }
      // The orders and the book matter most: say what failed of them.
      const failed = mine.status === 'rejected' ? mine.reason : book.status === 'rejected' ? book.reason : null;
      this.problem = failed === null ? '' : errorText(failed);
    } finally { this.loading = false; }
  }

  /** Older trades, a page more. */
  async olderTrades() {
    const last = this.trades[this.trades.length - 1];
    if (!last) return;
    try {
      const page = await this.service.market('swaps/history?before=' + last.at) as { swaps?: unknown; more?: unknown } | null;
      this.trades = mergeTrades(this.trades, parseTrades(page?.swaps));
      this.more = !!page?.more;
    } catch { this.more = false; }
  }

  /** Look until a just-made order shows up in the list. */
  async untilKnown(id: string) {
    for (let i = 0; i < 6 && !this.order(id); i++) {
      if (i) await new Promise(r => setTimeout(r, 1500));
      await this.refresh();
    }
  }

  get orders(): Order[] { return this.mine?.orders ?? []; }
  order = (id: string | undefined) => id ? this.orders.find(o => o.id === id) : undefined;
  get signedIn() { return this.book ? this.book.signedIn : this.mine?.signedIn ?? true; }
}
