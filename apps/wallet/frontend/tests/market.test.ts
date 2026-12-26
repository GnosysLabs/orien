import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Offer } from '../src/services/exchange.ts';
import {
  dayStats, pressure, reach, shareOf, stacked,
  age, bestBuy, bookRows, candles, change, chartRange, crosses, effective, localTime, menu, mergeTrades, money, namedPrice, offerPrice, ownSides, parseOwnTrades, tradesSince,
  parseRates, parseSales, ornPrice, parseTrades, perDollar, priceIn, sellPlan, solFromTyped, spread, totalSol, typedFromSol, volumeIn, worthMoney, worthOf, type Trade,
} from '../src/services/market.ts';

const buy = (id: number, orn: string, sol: string, mine = false): Offer => ({
  id, name: 'n' + id, orn, sol, ornTotal: orn, solTotal: sol, mine,
} as unknown as Offer);
const trade = (at: number, price: number, orn = 10): Trade => ({ at, orn, sol: orn * price, price });

test('rates keep only known money and fall back to the book for dollars', () => {
  assert.deepEqual(parseRates({ usd: 150, eur: 140, xyz: 3, gbp: 'x', jpy: -1 }), { usd: 150, eur: 140 });
  assert.deepEqual(parseRates(null, 148), { usd: 148 });
  assert.deepEqual(parseRates({ usd: 150 }, 148), { usd: 150 });
  assert.equal(effective('eur', { usd: 150 }), 'sol');
  assert.equal(effective('eur', { eur: 140 }), 'eur');
  assert.deepEqual(menu({ usd: 1, eur: 2 }), ['usd', 'sol', 'eur']);
});

test('prices convert between SOL and the chosen currency and back', () => {
  const rates = { usd: 150, jpy: 22_000 };
  assert.equal(priceIn(0.004, 'usd', rates, 'en-US'), '$0.6');
  assert.equal(priceIn(0.004, 'sol', rates, 'en-US'), '0.004 SOL');
  assert.equal(priceIn(0.004, 'eur', rates, 'en-US'), '0.004 SOL');
  assert.equal(money(12.345, 'usd', 'en-US'), '$12.35');
  assert.equal(namedPrice(0.004, 'usd', rates, 'en-US'), '$0.6 USD');
  assert.equal(namedPrice(0.004, 'eur', { eur: 100 }, 'de-DE'), '0,4\u00a0€ EUR');
  assert.equal(namedPrice(0.004, 'chf', { chf: 100 }, 'en-US'), 'CHF\u00a00.4');
  assert.equal(namedPrice(0.004, 'sol', rates, 'en-US'), '0.004 SOL');
  assert.equal(typedFromSol(0.004, 'usd', rates), '0.6');
  assert.ok(Math.abs(solFromTyped('0.6', 'usd', rates) - 0.004) < 1e-12);
  assert.ok(Math.abs(solFromTyped('1,500', 'jpy', rates) - 1500 / 22_000) < 1e-12);
  assert.equal(solFromTyped('0.5', 'sol', rates), 0.5);
  assert.ok(Number.isNaN(solFromTyped('abc', 'usd', rates)));
  assert.ok(Number.isNaN(solFromTyped('1', 'eur', rates)));
});

test('trades come from SOL swaps only, newest first, and merge without repeats', () => {
  const rows = parseTrades([
    { orn: 2e9, coin: 'sol', lamports: 1e7, at: 100 },
    { orn: 1e9, coin: 'btc', lamports: 1e7, at: 300 },
    { orn: 1e9, coin: 'sol', lamports: 4e6, at: 200 },
    { orn: 0, coin: 'sol', lamports: 4e6, at: 400 },
  ]);
  assert.deepEqual(rows.map(r => r.at), [200, 100]);
  assert.equal(rows[1]!.price, 0.005);
  const merged = mergeTrades(rows, [rows[0]!, { at: 300, orn: 1, sol: 0.004, price: 0.004 }]);
  assert.deepEqual(merged.map(r => r.at), [300, 200, 100]);
  assert.deepEqual(parseTrades('nope'), []);
});

test('trades kept from before the market’s first one are dropped, and none when it names no first', () => {
  const kept = [trade(300, 0.004), trade(200, 0.005), trade(199, 0.5)];
  assert.deepEqual(tradesSince(kept, 200).map(t => t.at), [300, 200]);
  assert.deepEqual(tradesSince(kept, undefined), kept);
});

test('candles open where the last one closed and skip quiet periods', () => {
  const h = 3600;
  const list = candles([trade(2 * h + 5, 0.006), trade(0 * h + 10, 0.004), trade(0 * h + 20, 0.005), trade(0 * h + 30, 0.0035), trade(2 * h + 50, 0.007)], '1h');
  assert.equal(list.length, 2);
  assert.deepEqual(list[0], { t: 0, o: 0.004, h: 0.005, l: 0.0035, c: 0.0035, v: 30 });
  assert.deepEqual(list[1], { t: 2 * h, o: 0.0035, h: 0.007, l: 0.0035, c: 0.007, v: 20 });
  assert.equal(candles([trade(0, 1), trade(4 * 3600, 2), trade(8 * 3600, 3)], '4h', 2).length, 2);
  assert.equal(candles([trade(10, 1), trade(86_400 + 10, 2)], '1d').length, 2);
  assert.equal(candles([trade(10, 1), trade(1000, 2)], '1d').length, 1);
  assert.equal(change(list).toFixed(2), '75.00');
  assert.equal(change([]), 0);
  assert.equal(localTime(7200, 60), 3600);
});

test('of trades in the same second, the one listed first is the latest', () => {
  const list = [trade(100, 0.00055), trade(100, 0.00052), trade(50, 0.00045)];
  assert.equal(candles(list, '1h')[0]!.c, 0.00055);
  assert.equal(dayStats(list, 200).change!.toFixed(2), '22.22');
  // One of them known already, the newer one read later; and an older page.
  assert.deepEqual(mergeTrades(list.slice(1), list).map(t => t.price), [0.00055, 0.00052, 0.00045]);
  assert.deepEqual(mergeTrades([trade(200, 0.0006), list[0]!], list.slice(1)).map(t => t.price), [0.0006, 0.00055, 0.00052, 0.00045]);
});

test('the price scale ignores one odd wick', () => {
  const list = [0.004, 0.0041, 0.0042, 0.004, 0.0041].map((p, i) => ({ t: i, o: p, h: p, l: p, c: p, v: 1 }));
  list[2]!.h = 0.05;
  const range = chartRange(list)!;
  assert.ok(range.max < 0.005);
  assert.equal(chartRange([]), null);
  const flat = chartRange([{ t: 0, o: 1, h: 1, l: 1, c: 1, v: 1 }])!;
  assert.ok(flat.min < 1 && flat.max > 1);
});

test('the book puts the cheapest sell and the dearest buy nearest the middle', () => {
  const sales = parseSales([
    { id: 1, coin: 'sol', side: 'sell', orn: 1000e9, lamports: 5e9, seller_online: true },
    { id: 2, coin: 'sol', side: 'sell', orn: 500e9, lamports: 2e9, seller_online: true },
    { id: 3, coin: 'sol', side: 'sell', orn: 500e9, lamports: 1e9, seller_online: false },
    { id: 4, coin: 'btc', side: 'sell', orn: 500e9, lamports: 1e9 },
  ]);
  assert.deepEqual(sales.map(s => s.id), [1, 2]);
  const book = bookRows([buy(10, '1000', '3'), buy(11, '500', '1.9'), buy(12, '2000', '2', true)], sales);
  assert.deepEqual(book.asks.map(r => r.id), [2, 1]);
  // The wallet's own buy order is listed too, marked, so it is never counted out of the depth.
  assert.deepEqual(book.bids.map(r => r.id), [11, 10, 12]);
  assert.deepEqual(book.bids.map(r => !!r.mine), [false, false, true]);
  assert.equal(book.bids[2]!.depth, 10);
  assert.equal(book.bids[1]!.depth, 5);
  assert.ok(book.asks.every(r => r.depth >= 1 && r.depth <= 10));
  const gap = spread(book)!;
  assert.ok(Math.abs(gap.amount - (0.004 - 0.0038)) < 1e-12);
  assert.ok(gap.percent > 0);
  assert.equal(spread({ asks: [], bids: book.bids }), null);
  assert.equal(offerPrice(buy(1, '0', '1')), 0);
});

test('a limit meets the other side at or better, in SOL and as typed in money', () => {
  assert.equal(crosses('buy', 0.004, 0.004), true);
  assert.equal(crosses('buy', 0.0039, 0.004), false);
  assert.equal(crosses('sell', 0.004, 0.004), true);
  assert.equal(crosses('sell', 0.0041, 0.004), false);
  // The book shows $0.60 for 0.004 SOL at 150: typing 0.60 meets it, 0.59 does not.
  assert.equal(crosses('buy', 0, 0.004, { typed: 0.6, rate: 150 }), true);
  assert.equal(crosses('buy', 0, 0.004, { typed: 0.59, rate: 150 }), false);
  assert.equal(crosses('sell', 0, 0.004, { typed: 0.6, rate: 150 }), true);
  assert.equal(crosses('sell', 0, 0.004, { typed: 0.61, rate: 150 }), false);
});

test('a sale fills the dearest buy orders first and respects a limit', () => {
  const offers = [buy(1, '1000', '3'), buy(2, '1000', '4'), buy(3, '1000', '5', true)];
  const whole = sellPlan(offers, 1_500_000_000_000n, '0.001');
  assert.deepEqual(whole.map(f => f.offer.id), [2, 1]);
  assert.equal(whole[0]!.orn, 1_000_000_000_000n);
  assert.equal(whole[1]!.orn, 500_000_000_000n);
  const limited = sellPlan(offers, 1_500_000_000_000n, '0.001', price => price >= 0.004);
  assert.deepEqual(limited.map(f => f.offer.id), [2]);
  assert.equal(sellPlan(offers, 1_000_000_000n, '0.001', price => price >= 0.01).length, 0);
  assert.equal(bestBuy(offers)!.id, 2);
  assert.equal(bestBuy([buy(3, '1000', '5', true)]), null);
});

test('a limit order total is price times amount, exactly', () => {
  assert.equal(totalSol(0.004, 250), '1');
  assert.equal(totalSol(0.0039, 100), '0.39');
  assert.equal(totalSol(0, 5), null);
  assert.equal(totalSol(1, 0), null);
});

test('how long ago reads as now, minutes, hours or a date', () => {
  assert.deepEqual(age(1000, 1030), { kind: 'now' });
  assert.deepEqual(age(1000, 1000 + 125), { kind: 'minutes', n: 2 });
  assert.deepEqual(age(1000, 1000 + 7300), { kind: 'hours', n: 2 });
  assert.deepEqual(age(1000, 1000 + 90_000), { kind: 'date' });
});

test('the book stacks totals from the middle outward and sizes bars by the larger side', () => {
  const row = (id: number, orn: number, sol: number) => ({ id, price: sol / orn, orn, sol, name: null, depth: 1 });
  const book = { asks: [row(1, 10, 1), row(2, 10, 3)], bids: [row(3, 10, 1), row(4, 5, 1)] };
  const { asks, bids } = stacked(book);
  assert.deepEqual(asks.map(x => x.total), [1, 4]);
  assert.deepEqual(bids.map(x => x.total), [1, 2]);
  assert.deepEqual(asks.map(x => x.orn), [10, 20]);
  assert.equal(asks[1]!.share, 1);
  assert.equal(bids[1]!.share, 0.5);
});

test('clicking an order trades everything down to it, five orders at most', () => {
  const row = (id: number, orn: number, extra = {}) => ({ id, price: id / 100, orn, sol: orn * id / 100, name: null, depth: 1, ...extra });
  const side = [row(1, 72.9139), row(2, 0.1), row(3, 50, { mine: true }), row(4, 0.2), row(5, 9, { offline: true }), row(6, 10), row(7, 20), row(8, 40), row(9, 80)];
  const at = (r: (typeof side)[number]) => { const { sol, ...rest } = reach(side, r); return rest; };
  assert.deepEqual(at(side[0]!), { price: 0.01, orn: 72.9139, short: false });
  // Own and absent orders are left out, and the sum is exact (0.1 + 0.2 is 0.3).
  assert.deepEqual(at(side[3]!), { price: 0.04, orn: 73.2139, short: false });
  assert.deepEqual(at(side[6]!), { price: 0.07, orn: 103.2139, short: false });
  // Deeper than five: it stops at the fifth, at that order's price.
  assert.deepEqual(at(side[8]!), { price: 0.07, orn: 103.2139, short: true });
  // The total is each order at its own price, not all at the last one's.
  assert.ok(Math.abs(reach(side, side[3]!).sol - (0.729139 + 0.002 + 0.008)) < 1e-12);
  assert.equal(reach(side, side[8]!).sol, reach(side, side[6]!).sol);
});

test('buy and sell pressure add up to 100 and are empty without orders', () => {
  const row = (orn: number) => ({ id: 1, price: 1, orn, sol: orn, name: null, depth: 1 });
  assert.deepEqual(pressure({ asks: [row(8)], bids: [row(92)] }), { buy: 92, sell: 8 });
  assert.deepEqual(pressure({ asks: [row(1)], bids: [row(2)] }), { buy: 67, sell: 33 });
  assert.equal(pressure({ asks: [], bids: [] }), null);
  assert.deepEqual(pressure({ asks: [row(5)], bids: [] }), { buy: 0, sell: 100 });
});

test('the 24h volume is in the chosen currency', () => {
  const rates = parseRates({ usd: 150, idr: 2_500_000 });
  assert.equal(volumeIn(2.5, 'usd', rates, 'en-US'), '$375.00');
  assert.equal(volumeIn(1.23, 'usd', rates, 'en-US'), '$184.50');
  assert.equal(volumeIn(82.345, 'usd', rates, 'en-US'), '$12,352');
  assert.equal(volumeIn(82.345, 'idr', rates, 'en-US').replace(/\s/g, ' '), 'IDR 205.9M');
  assert.equal(volumeIn(0, 'usd', rates, 'en-US'), '$0');
  // SOL when it is chosen, or while the chosen money has no rate; the heading says SOL then.
  assert.equal(volumeIn(82.345, 'sol', rates, 'en-US'), '82.35');
  assert.equal(volumeIn(82.345, 'eur', rates, 'en-US'), '82.35');
});

test('the 24h figures roll back from now, as exchanges count them', () => {
  const day = 86_400;
  const at = (n: number, price: number, orn = 10) => ({ at: n, orn, sol: orn * price, price });
  const trades = [at(3 * day, 1), at(9 * day, 2), at(10 * day, 3), at(10 * day + 100, 5), at(10 * day + 200, 4)];
  // Change runs from the last trade before the window (price 2) to the latest (4).
  const stats = dayStats(trades, 10 * day + 300);
  assert.equal(stats.high, 5);
  assert.equal(stats.low, 3);
  assert.equal(stats.orn, 30);
  assert.equal(stats.sol, 120);
  assert.equal(stats.change, 100);
  // A day later only the newest two are still inside.
  const later = dayStats(trades, 11 * day + 50);
  assert.deepEqual([later.high, later.low, later.orn], [5, 4, 20]);
  assert.ok(Math.abs(later.change! - 100 / 3) < 1e-9);
  // A quiet day: no range, no volume, the price unchanged since the last trade.
  assert.deepEqual(dayStats(trades, 12 * day), { change: 0, high: null, low: null, orn: 0, sol: 0 });
  // A market younger than a day opens at its first trade.
  assert.equal(dayStats([at(5, 2), at(50, 3)], 100).change, 50);
  assert.deepEqual(dayStats([], 100), { change: null, high: null, low: null, orn: 0, sol: 0 });
  assert.equal(dayStats([at(5, 1)], 10).change, null);
  // Out of order input is fine.
  assert.equal(dayStats([...trades].reverse(), 10 * day + 300).change, 100);
});

test('a typed amount lights the quick share it equals, within one step of rounding, or none', () => {
  assert.equal(shareOf(250, 1000, 1e-4), 25);
  assert.equal(shareOf(249.9999, 1000, 1e-4), 25);
  assert.equal(shareOf(1000, 1000, 1e-4), 100);
  assert.equal(shareOf(333, 1000, 1e-4), null);
  assert.equal(shareOf(0, 1000, 1e-4), null);
  assert.equal(shareOf(NaN, 1000, 1e-4), null);
  assert.equal(shareOf(5, 0, 1e-4), null);
  assert.equal(shareOf(12.5, 25, 0.01), 50);
  assert.equal(shareOf(12.49, 25, 0.01), 50);
  assert.equal(shareOf(12.4, 25, 0.01), null);
});

test("one's own trades are marked only where the Market says so", () => {
  const row = (at: number, orn: number, sol: number, mine?: unknown) => ({ at, orn: orn * 1e9, coin: 'sol', lamports: sol * 1e9, usd: 1, ...(mine ? { mine } : {}) });
  const trades = parseTrades([row(400, 100, 0.5), row(300, 100, 0.5), row(200, 50, 0.2), row(200, 50, 0.2), row(100, 7, 0.1)]);
  // Same size and price at another time is someone else's; of two alike, as many as were made.
  assert.deepEqual(ownSides(trades, parseOwnTrades([row(300, 100, 0.5, 'buy'), row(200, 50, 0.2, 'sell')])), [undefined, 'buy', 'sell', undefined, undefined]);
  // A Market from before `mine` answers with everyone's trades: none is taken for one's own.
  assert.deepEqual(parseOwnTrades([row(400, 100, 0.5), row(300, 100, 0.5, true)]), []);
  assert.deepEqual(parseOwnTrades('nope'), []);
});

test("a balance's worth follows the chosen money, by each coin's own price", () => {
  const rates = { usd: 150, eur: 135 };
  assert.equal(worthOf('SOL', 2, 'usd', rates, null), 300);
  assert.equal(worthOf('SOL', 2, 'eur', rates, null), 270);
  assert.equal(worthOf('ORN', 1000, 'eur', rates, 0.004), 540);
  assert.equal(worthOf('ORN', 1000, 'eur', rates, null), null, 'no recent trade, no worth');
  assert.equal(worthOf('USDC', 100, 'eur', rates, null), 90);
  assert.equal(worthOf('USDT', 100, 'usd', {}, null), 100, 'a stablecoin needs no rate for dollars');
  assert.equal(worthOf('BTC', 0.5, 'eur', rates, null, 100_000), 45_000);
  assert.equal(worthOf('BTC', 0.5, 'eur', rates, null), null, 'a coin with no known price');
  // Prices in SOL, or in money whose rate isn't known, tell the worth in dollars.
  assert.equal(worthOf('SOL', 2, 'sol', rates, null), 300);
  assert.equal(worthMoney('sol', rates), 'usd');
  assert.equal(worthMoney('jpy', rates), 'usd');
  assert.deepEqual(perDollar('eur', rates), { code: 'eur', rate: 0.9 });
  assert.deepEqual(perDollar('eur', {}), { code: 'usd', rate: 1 });
  for (const amount of [null, 0, NaN]) assert.equal(worthOf('SOL', amount, 'usd', rates, null), null);
  assert.equal(worthOf('SOL', 1, 'usd', {}, null), null);
});

test('ORN is priced by its latest trade, only within a day of it', () => {
  const trades: Trade[] = [{ at: 1_000_000, orn: 10, sol: 0.04, price: 0.004 }, { at: 999_000, orn: 10, sol: 0.05, price: 0.005 }];
  assert.equal(ornPrice(trades, 1_000_000 + 3600), 0.004);
  assert.equal(ornPrice(trades, 1_000_000 + 86_401), null);
  assert.equal(ornPrice([]), null);
});
