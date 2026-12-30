import { sellQuote, type Offer, type SellOffer } from './exchange.ts';
import { plain, toUnits } from './staking.ts';

// The pure parts of the Exchange screen: prices in the person's own money,
// the candles of the chart, the order book's rows, and what a Buy or Sell
// would do. Prices are SOL for one ORN; ORN and SOL are whole units.

/** Money the Exchange can show prices in, as the market lists SOL's price. */
export const currencies = ['usd', 'eur', 'gbp', 'cad', 'aud', 'jpy', 'inr', 'brl', 'mxn', 'chf', 'cny', 'krw', 'try',
  'ngn', 'php', 'idr', 'zar', 'sgd', 'hkd'] as const;
export type Fiat = (typeof currencies)[number];
/** A currency to price in: money, or SOL itself. */
export type Money = Fiat | 'sol';
/** What one SOL is worth in each currency the market knows. */
export type Rates = Partial<Record<Fiat, number>>;

export const isMoney = (text: unknown): text is Money => text === 'sol' || currencies.includes(text as Fiat);

/** The rates in the market's `solana` entry, plus USD from the order book when that is all there is. */
export function parseRates(solana: unknown, fallbackUsd?: number | null): Rates {
  const rates: Rates = {};
  const source = solana && typeof solana === 'object' ? solana as Record<string, unknown> : {};
  for (const code of currencies) {
    const value = source[code];
    if (typeof value === 'number' && Number.isFinite(value) && value > 0) rates[code] = value;
  }
  if (!rates.usd && fallbackUsd && fallbackUsd > 0) rates.usd = fallbackUsd;
  return rates;
}
/** The rate for one currency, or null for SOL and for money with no rate yet. */
export const rateOf = (rates: Rates, money: Money): number | null => money === 'sol' ? null : rates[money] ?? null;
/** The currency prices are really shown in: the chosen money, or SOL while its rate is unknown. */
export const effective = (chosen: Money, rates: Rates): Money => chosen !== 'sol' && rates[chosen] ? chosen : 'sol';
/** Currencies to offer: US dollars, SOL, then every other with a rate. */
export function menu(rates: Rates): Money[] {
  return ['usd', 'sol', ...currencies.filter(c => c !== 'usd' && rates[c])];
}

/** The money a balance's worth is told in: the chosen one, or dollars when prices are shown in SOL. */
export const worthMoney = (chosen: Money, rates: Rates): Fiat => {
  const shown = effective(chosen, rates);
  return shown === 'sol' ? 'usd' : shown;
};
/** The chosen money and what one dollar is in it; dollars themselves while its rate is unknown. */
export function perDollar(chosen: Money, rates: Rates): { code: Fiat; rate: number } {
  const code = worthMoney(chosen, rates);
  return rates.usd && rates[code] ? { code, rate: rates[code] / rates.usd } : { code: 'usd', rate: 1 };
}
/** SOL for one ORN at the latest trade, while that is under a day old. */
export function ornPrice(trades: readonly Trade[], now = Date.now() / 1000): number | null {
  const last = trades[0];
  return last && last.at >= now - DAY ? last.price : null;
}
/**
 * What a balance is worth in the chosen money, or null while that isn't known. ORN goes by its
 * price in SOL, and any other coin by its price in dollars (a stablecoin's is one).
 */
export function worthOf(unit: string, amount: number | null, chosen: Money, rates: Rates,
  orn: number | null, dollars?: number | null): number | null {
  if (amount === null || !(amount > 0)) return null;
  if (unit === 'SOL' || unit === 'ORN') {
    const rate = rates[worthMoney(chosen, rates)], sol = unit === 'SOL' ? 1 : orn;
    return rate && sol ? amount * sol * rate : null;
  }
  const price = dollars ?? (unit === 'USDC' || unit === 'USDT' ? 1 : null);
  return price ? amount * price * perDollar(chosen, rates).rate : null;
}
/** A currency's own name, in the reader's language. */
export function moneyName(code: Money, locale?: string): string {
  const upper = code.toUpperCase();
  if (code === 'sol') return upper;
  try { return new Intl.DisplayNames(locale, { type: 'currency' }).of(upper) ?? upper; } catch { return upper; }
}

// Making a number format is slow, and the order book writes hundreds of prices on every read of it: each is made once.
const formats = new Map<string, Intl.NumberFormat>();
function formatOf(locale: string | undefined, options: Intl.NumberFormatOptions): Intl.NumberFormat {
  const key = (locale ?? '') + JSON.stringify(options);
  let format = formats.get(key);
  if (!format) formats.set(key, format = new Intl.NumberFormat(locale, options));
  return format;
}

/** An amount of money, three figures under 1 and cents above. */
export function money(value: number, code: string, locale?: string): string {
  try {
    return formatOf(locale, {
      style: 'currency', currency: code.toUpperCase(),
      ...(Math.abs(value) < 1 ? { maximumSignificantDigits: 3 } : { maximumFractionDigits: 2 }),
    }).format(value);
  } catch { return value.toFixed(2) + ' ' + code.toUpperCase(); }
}
/** A SOL price for one ORN, as an order book writes it. */
export function bookUnit(unit: number): string {
  if (unit >= 1) return unit.toFixed(3);
  if (unit >= 0.01) return unit.toFixed(4);
  return Number(unit.toPrecision(4)).toString();
}
/** SOL in a Total column. */
export function bookTotal(sol: number): string {
  return sol >= 10 ? sol.toFixed(2) : sol >= 0.1 ? sol.toFixed(3) : Number(sol.toPrecision(3)).toString();
}
/** A price in a currency as typed: three figures under 1, cents above. */
export const fiatText = (value: number) => value < 1 ? String(Number(value.toPrecision(3))) : value.toFixed(2);
/** A number for a box: as many decimals as it needs, never more than `digits`. */
export const plainNumber = (value: number, digits = 9) => Number.isFinite(value) ? String(+value.toFixed(digits)) : '';
/** ORN, whole or with up to two decimals, grouped. */
export function ornText(orn: number, locale?: string, digits = 2): string {
  return formatOf(locale, { maximumFractionDigits: orn >= 1000 ? 0 : digits }).format(orn);
}

/** A SOL price shown in the chosen currency; in SOL when there is no rate. */
export function priceIn(sol: number, chosen: Money, rates: Rates, locale?: string): string {
  const rate = rateOf(rates, chosen);
  return rate ? money(sol * rate, chosen, locale) : bookUnit(sol) + ' SOL';
}
/** An amount of SOL changing hands, in the chosen currency: no cents from a thousand up, shortened from ten million. In SOL (a bare number) when there is no rate. */
export function volumeIn(sol: number, chosen: Money, rates: Rates, locale?: string): string {
  const rate = rateOf(rates, chosen);
  if (!rate) return ornText(sol, locale);
  const value = sol * rate;
  return value < 1000 ? money(value, chosen, locale) : formatOf(locale, {
    style: 'currency', currency: chosen.toUpperCase(),
    ...(value < 1e7 ? { maximumFractionDigits: 0 } : { notation: 'compact', maximumFractionDigits: 1 }),
  }).format(value);
}
/** A SOL price in the chosen currency, saying which: "$0.00849 USD". Once only, where the money is already written with its code. */
export function namedPrice(sol: number, chosen: Money, rates: Rates, locale?: string): string {
  const text = priceIn(sol, chosen, rates, locale), code = chosen.toUpperCase();
  return !rateOf(rates, chosen) || text.includes(code) ? text : text + ' ' + code;
}
/** A price in the chosen currency, typed, as SOL. NaN when it is not a price. */
export function solFromTyped(text: string, chosen: Money, rates: Rates): number {
  const typed = parseFloat(text.trim().replace(/,/g, ''));
  if (!(typed > 0)) return NaN;
  const rate = rateOf(rates, chosen);
  return chosen === 'sol' ? typed : rate ? typed / rate : NaN;
}
/** A SOL price written for a box in the chosen currency. */
export function typedFromSol(sol: number, chosen: Money, rates: Rates): string {
  const rate = rateOf(rates, chosen);
  return rate ? fiatText(sol * rate) : plainNumber(sol, 9);
}

// ---- Trades and candles ----

/** One finished trade: when, how much, and the SOL price of one ORN. */
export interface Trade { at: number; orn: number; sol: number; price: number }
const num = (value: unknown) => typeof value === 'number' && Number.isFinite(value) ? value : 0;

/** Trades out of the market's history page, SOL ones only, newest first. */
export function parseTrades(rows: unknown): Trade[] {
  if (!Array.isArray(rows)) return [];
  const out: Trade[] = [];
  for (const row of rows) {
    if (!row || typeof row !== 'object') continue;
    const r = row as Record<string, unknown>;
    if (r.coin !== 'sol') continue;
    const orn = num(r.orn) / 1e9, sol = num(r.lamports) / 1e9, at = num(r.at);
    if (orn > 0 && sol > 0 && at > 0) out.push({ at, orn, sol, price: sol / orn });
  }
  return out.sort((a, b) => b.at - a.at);
}
/** Newer trades on top of those already known, each only once. */
export function mergeTrades(have: readonly Trade[], more: readonly Trade[]): Trade[] {
  const key = (x: Trade) => `${x.at}:${x.orn}:${x.sol}`;
  const seen = new Set(have.map(key));
  const added = more.filter(x => !seen.has(key(x)));
  if (!added.length) return have.slice();
  // Of trades in the same second, those that came with a newer page are the newer ones.
  const newer = !!have[0] && added[0]!.at >= have[0].at;
  return (newer ? [...added, ...have] : [...have, ...added]).sort((a, b) => b.at - a.at);
}

/** Trades listed newest first, turned oldest first: also those of the same second. */
const oldestFirst = (trades: readonly Trade[]) => [...trades].reverse().sort((a, b) => a.at - b.at);

/** The trades that count, by the time the market's history names (`since`): earlier ones were tests. All of them when it names none. */
export const tradesSince = (trades: readonly Trade[], since: unknown): Trade[] =>
  typeof since === 'number' ? trades.filter(x => x.at >= since) : trades.slice();

/** One of the person's own trades: a trade as the history lists it, and the side they were on. */
export interface OwnTrade { at: number; orn: number; sol: number; side: Side }
/**
 * The person's own trades out of `swaps/history?mine=1`. A Market that doesn't know `mine` answers
 * with everyone's: a row that names no side is not taken for theirs.
 */
export function parseOwnTrades(rows: unknown): OwnTrade[] {
  if (!Array.isArray(rows)) return [];
  return rows.flatMap(row => {
    const side = (row as { mine?: unknown } | null)?.mine;
    return side === 'buy' || side === 'sell' ? parseTrades([row]).map(({ at, orn, sol }) => ({ at, orn, sol, side })) : [];
  });
}
/**
 * Which side the person was on in each of `trades`, undefined where it isn't theirs. The history
 * names nobody, so they are found by exact time, ORN and SOL; of trades alike in all three, only
 * as many are marked as the person made.
 */
export function ownSides(trades: readonly Trade[], own: readonly OwnTrade[]): (Side | undefined)[] {
  const key = (x: Trade | OwnTrade) => `${x.at}:${x.orn}:${x.sol}`;
  const left = new Map<string, Side[]>();
  for (const x of own) left.set(key(x), [...left.get(key(x)) ?? [], x.side]);
  return trades.map(x => left.get(key(x))?.shift());
}

export const frames = { '1h': 3600, '4h': 14_400, '1d': 86_400 } as const;
export type Frame = keyof typeof frames;
export const isFrame = (text: unknown): text is Frame => typeof text === 'string' && text in frames;

export interface Candle { t: number; o: number; h: number; l: number; c: number; v: number }
/**
 * A candle for each period that had trades, as charts draw a quiet market:
 * none for the hours in between. Each opens where the one before closed.
 * The latest `most`.
 */
export function candles(trades: readonly Trade[], frame: Frame, most = 60): Candle[] {
  const step = frames[frame];
  const out: Candle[] = [];
  let previous: number | null = null;
  for (const x of oldestFirst(trades)) {
    const t = Math.floor(x.at / step) * step;
    let c = out[out.length - 1];
    if (!c || c.t !== t) {
      const open: number = previous ?? x.price;
      c = { t, o: open, h: open, l: open, c: open, v: 0 };
      out.push(c);
    }
    c.h = Math.max(c.h, x.price); c.l = Math.min(c.l, x.price); c.c = x.price; c.v += x.orn;
    previous = x.price;
  }
  return out.slice(-most);
}
/**
 * Where the price scale should sit: where prices mostly were (opens and
 * closes), so one odd trade's wick runs off the edge and flattens nothing.
 */
export function chartRange(list: readonly Candle[]): { min: number; max: number } | null {
  if (!list.length) return null;
  const values = list.flatMap(c => [c.o, c.c]).sort((a, b) => a - b);
  const at = (share: number) => values[Math.round(share * (values.length - 1))]!;
  const last = list[list.length - 1]!.c;
  let min = Math.min(at(0.05), last), max = Math.max(at(0.95), last);
  if (max === min) { max *= 1.05; min *= 0.95; }
  return { min, max };
}
/** The change over the candles shown, in percent. */
export function change(list: readonly Candle[]): number {
  const first = list[0], last = list[list.length - 1];
  return first && last && first.o > 0 ? (last.c / first.o - 1) * 100 : 0;
}
/** Chart times are drawn as UTC, so shift them to this person's clock. */
export const localTime = (seconds: number, offsetMinutes: number) => seconds - offsetMinutes * 60;

// ---- The order book ----

/** An open order of someone else's, as a row of the book. */
export interface Row {
  id: number; price: number; orn: number; sol: number; name: string | null;
  /** 1 to 10: how much of the largest order on its side this is. */
  depth: number;
  /** The buy order itself, for selling into; sell offers are shown only. */
  offer?: Offer;
  /** An offer (sell or buy) of this wallet's own, or a sell offer whose seller is away. */
  mine?: boolean; offline?: boolean;
}
/** A sell offer the market lists. This wallet can show it but not take it. */
export interface Sale { id: number; name: string | null; orn: number; sol: number; price: number; mine?: boolean; offline?: boolean }

/** Sell offers out of the market's list of open offers. */
export function parseSales(offers: unknown): Sale[] {
  if (!Array.isArray(offers)) return [];
  const out: Sale[] = [];
  for (const raw of offers) {
    if (!raw || typeof raw !== 'object') continue;
    const o = raw as Record<string, unknown>;
    if (o.coin !== 'sol' || o.side === 'buy' || o.seller_online === false) continue;
    const orn = num(o.orn) / 1e9, sol = num(o.lamports) / 1e9;
    if (orn > 0 && sol > 0) out.push({ id: num(o.id), name: typeof o.seller_name === 'string' ? o.seller_name : null, orn, sol, price: sol / orn });
  }
  return out;
}
/** Standing sell offers of the exchange as sales for the book, with their own and absent sellers marked. */
export function offerSales(offers: readonly SellOffer[]): Sale[] {
  const out: Sale[] = [];
  for (const o of offers) {
    if (o.offline && !o.mine) continue; // a seller who is away is not on the book
    if (o.stage && o.stage !== 'open') continue; // nor is one's own while its ORN go in or come back
    const orn = unitsOf(o.orn), sol = unitsOf(o.sol), price = Number(o.price);
    if (orn > 0 && sol > 0 && price > 0) out.push({ id: o.id, name: o.seller || null, orn, sol, price, mine: o.mine, offline: o.offline });
  }
  return out;
}
/** A buy order's whole units. */
export const unitsOf = (text: string) => Number(toUnits(text) ?? 0n) / 1e9;
export const offerPrice = (offer: Pick<Offer, 'orn' | 'sol'>) => {
  const orn = unitsOf(offer.orn);
  return orn > 0 ? unitsOf(offer.sol) / orn : 0;
};

const depthOf = (orn: number, most: number) => Math.max(1, Math.min(10, Math.ceil(orn / most * 10)));

export interface Book { asks: Row[]; bids: Row[] }
/**
 * Sell orders cheapest first and buy orders dearest first; orders of the
 * person's own are left out (they live under Your orders).
 */
export function bookRows(buys: readonly Offer[], sales: readonly Sale[]): Book {
  // At one price, in the order the wallet takes them.
  const asks = [...sales].sort((a, b) => a.price - b.price || a.id - b.id);
  const bids = buys.map(o => ({ o, orn: unitsOf(o.orn), sol: unitsOf(o.sol), price: offerPrice(o) }))
    .filter(x => x.orn > 0).sort((a, b) => b.price - a.price);
  const mostAsk = Math.max(1, ...asks.map(a => a.orn)), mostBid = Math.max(1, ...bids.map(b => b.orn));
  return {
    asks: asks.map(a => ({ id: a.id, price: a.price, orn: a.orn, sol: a.sol, name: a.name, depth: depthOf(a.orn, mostAsk), mine: a.mine, offline: a.offline })),
    bids: bids.map(b => ({ id: b.o.id, price: b.price, orn: b.orn, sol: b.sol, name: b.o.name, depth: depthOf(b.orn, mostBid), offer: b.o, mine: b.o.mine })),
  };
}
/** A book row with what the orders up to and including it come to, counted from the middle outward. */
export interface Stacked { row: Row; total: number; orn: number; share: number }
/**
 * The cumulative SOL and ORN of a side, nearest the middle first, each with
 * its share (0 to 1) of the larger side's total, for the depth bars.
 */
export function stacked(book: Book): { asks: Stacked[]; bids: Stacked[] } {
  const run = (rows: readonly Row[]) => {
    let total = 0, orn = 0;
    return rows.map(row => { total += row.sol; orn += row.orn; return { row, total, orn, share: 0 }; });
  };
  const asks = run(book.asks), bids = run(book.bids);
  const most = Math.max(asks[asks.length - 1]?.total ?? 0, bids[bids.length - 1]?.total ?? 0);
  for (const x of [...asks, ...bids]) x.share = most > 0 ? x.total / most : 0;
  return { asks, bids };
}
const unitsIn = (whole: number) => BigInt(Math.round(whole * 1e9));
/** What clicking an order trades: everything from the best order down to it. */
export interface Reach {
  /** The worst price on the way, in SOL for one ORN: the limit. */
  price: number; orn: number;
  /** What they come to, each at its own price. */
  sol: number;
  /** The order lies deeper than one trade reaches, so this stops before it. */
  short: boolean;
}
/**
 * Trading through a side of the book (best first) down to `row`, leaving out
 * this wallet's own orders and absent sellers, `mostFills` orders at most.
 */
export function reach(side: readonly Row[], row: Row): Reach {
  const path = side.slice(0, side.findIndex(r => r.id === row.id) + 1).filter(r => !r.mine && !r.offline);
  const taken = path.slice(0, mostFills);
  // Added up in units, so the amount is every order's whole size to the last decimal.
  const units = taken.reduce((sum, r) => sum + unitsIn(r.orn), 0n);
  return { price: taken[taken.length - 1]?.price ?? row.price, orn: Number(units) / 1e9, sol: taken.reduce((sum, r) => sum + r.sol, 0), short: path.length > taken.length };
}
/** Sell offers a buy at a limit takes from, cheapest first. */
export const metAsks = (offers: readonly SellOffer[], meets: (price: number) => boolean) =>
  offers.filter(o => !o.mine && !o.offline && Number(o.price) > 0 && meets(Number(o.price)))
    .sort((a, b) => Number(a.price) - Number(b.price) || a.id - b.id);
/** What `orn` costs from `asks` (cheapest first), each at its own price, and how many of them it takes. */
export function costOf(asks: readonly SellOffer[], orn: number): { sol: number; parts: number } {
  let left = orn > 0 ? orn : 0, sol = 0, parts = 0;
  for (const ask of asks.slice(0, mostFills)) {
    if (!(left > 1e-9)) break;
    const size = unitsOf(ask.orn), part = Math.min(left, size);
    if (!(part > 0)) continue;
    sol += unitsOf(ask.sol) * part / size; left -= part; parts++;
  }
  return { sol, parts };
}
/** Buy against sell pressure from the ORN waiting on each side, in whole percent that add up to 100. */
export function pressure(book: Book): { buy: number; sell: number } | null {
  const buy = book.bids.reduce((sum, r) => sum + r.orn, 0), sell = book.asks.reduce((sum, r) => sum + r.orn, 0);
  if (!(buy + sell > 0)) return null;
  const share = Math.round(buy / (buy + sell) * 100);
  return { buy: share, sell: 100 - share };
}
/** A day, in seconds. */
export const DAY = 86_400;
/**
 * The 24 hours up to `now` (in seconds), as exchanges show them: the change
 * from the price a day ago (the last trade before the window, else the first
 * trade in it) to the latest trade, and the range and volume of the trades in
 * the window. With no trade in the window there is no range, the volume is 0
 * and the price has not moved.
 */
export function dayStats(trades: readonly Trade[], now: number): { change: number | null; high: number | null; low: number | null; orn: number; sol: number } {
  const sorted = oldestFirst(trades);
  const latest = sorted[sorted.length - 1];
  if (!latest) return { change: null, high: null, low: null, orn: 0, sol: 0 };
  const from = now - DAY;
  const within = sorted.filter(x => x.at > from);
  const before = sorted.filter(x => x.at <= from).pop();
  const open = before ?? within[0]!;
  const prices = within.map(x => x.price);
  return {
    change: before || within.length > 1 ? (latest.price / open.price - 1) * 100 : null,
    high: prices.length ? Math.max(...prices) : null, low: prices.length ? Math.min(...prices) : null,
    orn: within.reduce((sum, x) => sum + x.orn, 0), sol: within.reduce((sum, x) => sum + x.sol, 0),
  };
}
/** The gap between the cheapest sell order and the dearest buy order. */
export function spread(book: Book): { amount: number; percent: number } | null {
  const ask = book.asks[0], bid = book.bids[0];
  if (!ask || !bid) return null;
  const amount = Math.max(0, ask.price - bid.price);
  return { amount, percent: ask.price > 0 ? amount / ask.price * 100 : 0 };
}

// ---- What Buy or Sell would do ----

export type Side = 'buy' | 'sell';
/**
 * Whether a limit price meets the best order on the other side: a buy at or
 * above the cheapest sell, a sale at or below the dearest buy. In money, the
 * price as the book shows it is met by typing that figure.
 */
export function crosses(side: Side, limit: number, best: number, shownAs?: { typed: number; rate: number }): boolean {
  if (shownAs) {
    const rounded = Number(fiatText(best * shownAs.rate));
    return side === 'buy' ? shownAs.typed >= rounded * (1 - 1e-9) : shownAs.typed <= rounded * (1 + 1e-9);
  }
  return side === 'buy' ? limit >= best * (1 - 1e-9) : limit <= best * (1 + 1e-9);
}

/** One sale into a buy order: its units, and the SOL the buyer pays for them. */
export interface Fill { offer: Offer; orn: bigint; sol: bigint }
/** Most orders one Sell may take at once; each is a swap of its own. */
export const mostFills = 5;
const STEP = 100_000n;

/**
 * Selling `want` ORN units into buy orders, dearest first, each whole or in
 * the parts its order allows. `limit` keeps it to orders at or above a price
 * (SOL for one ORN) through `meets`.
 */
export function sellPlan(offers: readonly Offer[], want: bigint, minPartSol: string,
  meets: (price: number) => boolean = () => true): Fill[] {
  const fills: Fill[] = [];
  let left = want;
  const bids = offers.filter(o => !o.mine && meets(offerPrice(o))).sort((a, b) => offerPrice(b) - offerPrice(a));
  for (const offer of bids) {
    if (fills.length >= mostFills || left <= 0n) break;
    const size = toUnits(offer.orn) ?? 0n;
    if (size <= 0n) continue;
    if (size <= left) {
      const q = sellQuote(offer, offer.orn, minPartSol);
      if (!q.problem || q.problem === 'balance') { fills.push({ offer, orn: q.orn, sol: q.sol }); left -= q.orn; }
      continue;
    }
    let part = left / STEP * STEP;
    let q = sellQuote(offer, plain(part), minPartSol);
    // Too much would leave a sliver behind: sell up to what still leaves enough.
    if (q.problem === 'leaves' && q.most !== undefined) {
      part = q.most / STEP * STEP;
      q = sellQuote(offer, plain(part), minPartSol);
    }
    if (part <= 0n || q.problem) continue;
    fills.push({ offer, orn: q.orn, sol: q.sol });
    left -= q.orn;
  }
  return fills;
}
export const fillTotals = (fills: readonly Fill[]) =>
  fills.reduce((sum, f) => ({ orn: sum.orn + f.orn, sol: sum.sol + f.sol }), { orn: 0n, sol: 0n });

/** The best buy order of someone else's, to sell into: the dearest. */
export const bestBuy = (offers: readonly Offer[]) =>
  offers.filter(o => !o.mine && offerPrice(o) > 0).sort((a, b) => offerPrice(b) - offerPrice(a))[0] ?? null;

/** The SOL a limit order costs: price times amount, to nine decimals, or null. */
export function totalSol(price: number, orn: number): string | null {
  if (!(price > 0) || !(orn > 0)) return null;
  const text = (price * orn).toFixed(9).replace(/\.?0+$/, '');
  return toUnits(text) ? text : null;
}

/** How long ago: just now, minutes, hours, or past a day a date. */
export type Age = { kind: 'now' } | { kind: 'minutes' | 'hours'; n: number } | { kind: 'date' };
export function age(at: number, now: number): Age {
  const s = now - at;
  if (s < 60) return { kind: 'now' };
  if (s < 3600) return { kind: 'minutes', n: Math.floor(s / 60) };
  if (s < 86_400) return { kind: 'hours', n: Math.floor(s / 3600) };
  return { kind: 'date' };
}

/**
 * Which of the quick shares (25, 50, 75, Max) an amount typed by hand equals, if
 * any: the share of `whole`, rounded down to `step` as the buttons fill it.
 */
export function shareOf(typed: number, whole: number, step: number, shares: readonly number[] = [25, 50, 75, 100]): number | null {
  if (!(typed > 0) || !(whole > 0) || !(step > 0)) return null;
  return shares.find(share => Math.abs(typed - whole * share / 100) < step * 1.0001) ?? null;
}
