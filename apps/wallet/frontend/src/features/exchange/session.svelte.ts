import { errorText, findOrder, OneRead, parseOffers, Placing, Poller, recheckDelay, type Book, type Mine, type OrienExchange, type Order, type Sellable, type SellOffer } from '../../services/exchange.ts';
import { GoalSession } from './goal.svelte.ts';
import { listingOf, Opened } from './listing.ts';
import { readSizes, type Line, type Sizes } from './sizes.ts';
import { DAY, isFrame, isMoney, mergeTrades, parseOwnTrades, parseRates, parseSales, parseTrades, tradesSince, unitsOf, type Frame, type Money, type OwnTrade, type Rates, type Sale, type Trade } from '../../services/market.ts';

const saved = (key: string) => { try { return localStorage.getItem(key); } catch { return null; } };
const save = (key: string, value: string) => { try { localStorage.setItem(key, value); } catch { /* not kept */ } };

/** The orders the book shows: both sides, or only one. */
export type BookView = 'all' | 'buy' | 'sell';
const isBookView = (text: unknown): text is BookView => text === 'all' || text === 'buy' || text === 'sell';

/** How often the prices behind the wallet's balances are read; the market renews its own every five minutes. */
const pricesEvery = 120_000;
/** How often the book is read while an order of one's own is on its way there. */
const bookEvery = 5_000;
type HistoryPage = { swaps?: unknown; more?: unknown; since?: unknown };
/** When the oldest row of a history page finished, whatever its coin: where the next page starts. */
function oldestAt(rows: unknown): number | null {
  if (!Array.isArray(rows)) return null;
  const at = rows.map(r => (r as { at?: unknown } | null)?.at).filter((n): n is number => typeof n === 'number' && n > 0);
  return at.length ? Math.min(...at) : null;
}

/** What the Orien Exchange screen knows: the order book, the market's prices and trades, and this wallet's orders. */
export class ExchangeSession {
  book = $state.raw<Book>();
  mine = $state.raw<Mine>();
  /** Sell offers the market lists; shown, not taken. */
  sales = $state.raw<Sale[]>([]);
  /** Standing sell offers on the book, this wallet's own among them. */
  offers = $state.raw<SellOffer[]>([]);
  /** Whether the engine has answered for the offers; until then the market's own listing stands in. */
  offersKnown = $state(false);
  /** This wallet's ORN: free, in sell orders, and the most one more order can list. */
  sellable = $state.raw<Sellable>();
  /** SOL's price in each currency the market knows. */
  rates = $state.raw<Rates>({});
  /** Finished trades, newest first. */
  trades = $state.raw<Trade[]>([]);
  /** The person's own finished trades, to mark them among everyone's. */
  own = $state.raw<OwnTrade[]>([]);
  /** Whether older trades can still be asked for. */
  more = $state(false);
  /** Whether the market has answered at all. */
  marketKnown = $state(false);
  /** SOL the wallet found and returned by itself; shown once until dismissed. */
  recovered = $state.raw<{ sol: string; to: string }>();
  /** What failed of the book, or else of the orders: the two that matter most. */
  problem = $state('');
  private failed = { book: '', mine: '' };
  private failure(of: 'book' | 'mine', text: string) { this.failed[of] = text; this.problem = this.failed.book || this.failed.mine; }
  /** Whether the market's side is being read. */
  loading = $state(false);
  /** The order whose page is open. */
  paying = $state<string>();
  /** The money prices are shown in, and the chart's candle length, kept on this device. */
  money = $state<Money>(isMoney(saved('ex-cur')) ? saved('ex-cur') as Money : 'usd');
  frame = $state<Frame>(isFrame(saved('ex-chart-tf')) ? saved('ex-chart-tf') as Frame : '1h');
  /** Which side of the order book shows, kept on this device. */
  bookView = $state<BookView>(isBookView(saved('ex-book-view')) ? saved('ex-book-view') as BookView : 'all');
  /** Where the person dragged the lines between the panels, kept on this device. */
  sizes = $state.raw<Sizes>(readSizes(saved('ex-sizes')));
  /** The order pointed at, by its row in the book (openOrders.ts): it lights up there and under
   *  Open orders, and the list that isn't pointed at scrolls to it. */
  linked = $state.raw<{ row: string; from: 'book' | 'orders' }>();
  /** The day's shared trades goal, in the page's top bar. */
  readonly goal: GoalSession;
  /** Places buy orders; kept here so leaving the page and coming back can't place one twice. */
  readonly placing: Placing;
  // The book and the market are read apart from this wallet's own orders: those step through Solana,
  // which can take long, and the book must not stand still meanwhile.
  private board: Poller;
  private steps: Poller;
  private bookRead = new OneRead(() => this.readBook());
  private mineRead = new OneRead(() => this.readMine());
  constructor(readonly service: OrienExchange) {
    this.goal = new GoalSession(service);
    this.placing = new Placing(service);
    // Last time's prices and trades show at once, before the first answer arrives.
    try {
      const kept = JSON.parse(saved('ex-last') ?? 'null') as { trades?: Trade[]; sales?: Sale[]; rates?: Rates } | null;
      if (kept && Array.isArray(kept.trades) && Array.isArray(kept.sales) && kept.rates && typeof kept.rates === 'object') {
        this.trades = kept.trades; this.sales = kept.sales; this.rates = kept.rates; this.marketKnown = true;
      }
    } catch { /* nothing kept */ }
    this.board = new Poller(() => this.readBoard(), undefined, () => document.hidden);
    this.steps = new Poller(() => this.mineRead.run(), undefined, () => document.hidden);
  }

  setMoney(money: Money) { this.money = money; save('ex-cur', money); }
  setFrame(frame: Frame) { this.frame = frame; save('ex-chart-tf', frame); }
  setBookView(view: BookView) { this.bookView = view; save('ex-book-view', view); }
  /** Without a share, the line goes back to its usual place. */
  resize(line: Line, share: number | undefined) { this.sizes = { ...this.sizes, [line]: share }; }
  keepSizes() { save('ex-sizes', JSON.stringify(this.sizes)); }
  link(row: string | undefined, from: 'book' | 'orders') { this.linked = row ? { row, from } : undefined; }
  dismissRecovered() { this.recovered = undefined; }
  private quick: ReturnType<typeof setInterval> | undefined;
  private again = () => { void this.refresh(); };
  private back = () => { this.again(); void this.goal.refresh(); };
  start() {
    this.board.start();
    this.steps.start();
    this.goal.start();
    // Signing in happens elsewhere in the app: look again on coming back, and quickly while signed out.
    window.addEventListener('focus', this.back);
    document.addEventListener('visibilitychange', this.back);
    this.quick = setInterval(() => { if (recheckDelay(this.signedIn) !== null) this.again(); }, 3_000);
    // While a swap or order is under way, its checklist follows every step: the orders are read
    // every 2 seconds (the wallet steps them in the background and answers at once). And while one
    // is on its way to the book, the book is read often, so it shows there as soon as it is in.
    this.follow = setInterval(() => {
      if (document.hidden) return;
      if (this.moving) void this.mineRead.run();
      if (this.goingUp && Date.now() - this.bookRead.began >= bookEvery) void this.bookRead.run();
    }, 2_000);
  }
  private follow: ReturnType<typeof setInterval> | undefined;
  private get moving() { return this.orders.some(o => !['done', 'cancelled', 'open'].includes(o.stage)); }
  private opened = new Opened();
  /** Where an order is on its way to the public order book; nothing once it is there. */
  listing(order: Order) {
    const listed = order.kind === 'offer' ? this.offers.some(o => o.mine && o.id === order.offer && (o.stage ?? 'open') === 'open')
      : !!this.book?.offers.some(o => o.mine && o.id === order.serverId);
    return listingOf(order, listed, this.opened.of(order.id), Date.now() / 1000, this.offers);
  }
  /** One that takes long waits for the usual reads. */
  private get goingUp() { return this.orders.some(o => { const listing = this.listing(o); return !!listing && !listing.slow; }); }
  private locks: string | undefined;
  /** An order just opened, or a sell order's ORN were locked, sold or given back: the book is read at once, and what is locked. */
  private ordersMoved(opened: boolean) {
    const now = this.orders.filter(o => o.locked).map(o => `${o.id}:${o.stage}:${o.orn}`).join(' '), before = this.locks;
    this.locks = now;
    const locksMoved = before !== undefined && now !== before;
    if (opened || locksMoved) void this.bookRead.fresh();
    if (locksMoved) void this.readSellable();
  }
  private async readMine() {
    try {
      const mine = await this.service.mine();
      const opened = this.opened.see(mine.orders, Date.now() / 1000);
      this.mine = mine;
      this.failure('mine', mine.problem ? errorText(mine.problem) : '');
      this.goalMoved(); this.ordersMoved(opened);
      if (mine.recovered) this.recovered = mine.recovered;
    } catch (error) { this.failure('mine', errorText(error)); }
  }
  stop() {
    this.board.stop();
    this.steps.stop();
    this.goal.stop();
    window.removeEventListener('focus', this.back);
    document.removeEventListener('visibilitychange', this.back);
    if (this.quick) clearInterval(this.quick);
    if (this.follow) clearInterval(this.follow);
    this.quick = undefined; this.follow = undefined;
  }
  private seen: { done: number; signedIn: boolean } | undefined;
  /** A trade of one's own just finished, or the person signed in or out: the day's goal is read at once. */
  private goalMoved() {
    const now = { done: this.orders.filter(o => o.stage === 'done').length, signedIn: this.signedIn };
    const before = this.seen;
    this.seen = now;
    if (before && (now.done > before.done || now.signedIn !== before.signedIn)) void this.goal.refresh();
  }
  private readOffers = () => this.service.offers().then(offers => { this.offers = parseOffers(offers); this.offersKnown = true; }, () => {});
  /** What was known stays while the network can't say. */
  readSellable = () => this.service.sellable().then(sellable => { this.sellable = sellable; }, () => {});
  /** The ORN in this wallet's sell orders, when there are any. They have left its balance. */
  get inOrders(): string | undefined { return this.sellable && unitsOf(this.sellable.locked) > 0 ? this.sellable.locked : undefined; }
  /** Everything read now; what is already being read, once. */
  async refresh() { await Promise.all([this.board.tick(), this.steps.tick()]); }

  /** The public order book: both its sides, each shown the moment it arrives. */
  private async readBook() {
    await Promise.all([
      this.service.book().then(
        book => { this.book = book; this.failure('book', ''); if (!this.marketKnown && book.solUsd) this.rates = parseRates(null, book.solUsd); if (this.mine) this.goalMoved(); },
        reason => { this.failure('book', errorText(reason)); }),
      this.readOffers(),
    ]);
  }

  /** Everything the page shows but this wallet's own orders. */
  private async readBoard() {
    this.loading = true;
    try {
      await Promise.allSettled([
        this.bookRead.run(),
        this.readSellable(),
        this.readMarket(),
        this.service.market('swaps/history?mine=1').then(
          page => { this.own = parseOwnTrades((page as HistoryPage | null)?.swaps); },
          // Signed out, nobody's trades are the person's; otherwise those known stay marked.
          reason => { if (errorText(reason) === 'signed-out') this.own = []; }),
      ]);
    } finally { this.loading = false; }
  }

  /** The market's own half: its sell offers, SOL's price in every currency, and the latest trades. */
  private async readMarket() {
    this.marketAt = Date.now();
    await Promise.allSettled([
      this.service.market('swaps?coins=sol&sides=sell').then(value => {
        const page = value as { offers?: unknown; solana?: unknown } | null;
        this.sales = parseSales(page?.offers);
        // A currency missing from one answer keeps its last rate, so the amounts typed in it keep their money.
        this.rates = { ...this.rates, ...parseRates(page?.solana, this.book?.solUsd) };
        this.marketKnown = true;
      }),
      this.latestTrades(),
    ]);
    if (this.marketKnown) save('ex-last', JSON.stringify({ trades: this.trades.slice(0, 400), sales: this.sales, rates: this.rates }));
  }
  private marketAt = 0;
  /** Keeps the prices the wallet's balances are valued at, while they are on screen and the Exchange isn't. */
  watchPrices() {
    const poller = new Poller(async () => {
      if (Date.now() - this.marketAt >= pricesEvery - 1_000) await this.readMarket();
    }, pricesEvery, () => document.hidden);
    const again = () => { void poller.tick(); };
    poller.start();
    document.addEventListener('visibilitychange', again);
    return () => { poller.stop(); document.removeEventListener('visibilitychange', again); };
  }

  /**
   * The newest trades, then older pages until the last 24 hours are all known
   * and one trade before them (the price a day ago), for the 24h figures. A
   * page that brings nothing new means the rest was already read.
   */
  private async latestTrades() {
    const first = !this.trades.length;
    const from = Date.now() / 1000 - DAY;
    let page = await this.service.market('swaps/history') as HistoryPage | null;
    // Trades kept from last time may be older than the market shows now.
    this.trades = tradesSince(this.trades, page?.since);
    for (let pages = 1; ; pages++) {
      const known = this.trades.length;
      this.trades = mergeTrades(this.trades, parseTrades(page?.swaps));
      const oldest = oldestAt(page?.swaps);
      if (!page?.more || oldest === null || oldest <= from || this.trades.length === known || pages >= 20) break;
      page = await this.service.market('swaps/history?before=' + oldest) as HistoryPage | null;
    }
    if (first) this.more = !!page?.more;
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
      else void this.board.tick();
      await this.mineRead.run();
    }
  }

  /** This wallet's own standing offers. */
  get myOffers(): SellOffer[] { return this.offers.filter(o => o.mine); }
  get orders(): Order[] { return this.mine?.orders ?? []; }
  order = (id: string | undefined) => findOrder(this.orders, id);
  get signedIn() { return this.book ? this.book.signedIn : this.mine?.signedIn ?? true; }
}
