import { errorText, Poller, type Book, type Mine, type OrienExchange, type Order } from '../../services/exchange.ts';

/** What the Orien Exchange screens know: the order book and this wallet's orders. */
export class ExchangeSession {
  book = $state.raw<Book>();
  mine = $state.raw<Mine>();
  /** SOL the wallet found and returned by itself; shown once until dismissed. */
  recovered = $state.raw<{ sol: string; to: string }>();
  problem = $state('');
  loading = $state(false);
  /** The buyer order whose payment screen is showing. */
  paying = $state<string>();
  private poller: Poller;
  constructor(readonly service: OrienExchange) {
    this.poller = new Poller(() => this.read(), undefined, () => document.hidden);
  }

  dismissRecovered() { this.recovered = undefined; }
  start() { this.poller.start(); }
  stop() { this.poller.stop(); }
  /** One read now, unless one is already running. */
  refresh() { return this.poller.tick(); }

  // Orders first: reading them also moves each one along in the background.
  private async read() {
    this.loading = true;
    try {
      const [mine, book] = await Promise.allSettled([this.service.mine(), this.service.book()]);
      if (mine.status === 'fulfilled') { this.mine = mine.value; if (mine.value.recovered) this.recovered = mine.value.recovered; }
      if (book.status === 'fulfilled') this.book = book.value;
      const failed = mine.status === 'rejected' ? mine.reason : book.status === 'rejected' ? book.reason : null;
      this.problem = failed === null ? '' : errorText(failed);
    } finally { this.loading = false; }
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
