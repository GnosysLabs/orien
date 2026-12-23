import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  amount, buyProblem, cappedReason, ceilingOf, findOrder, offerSale, orderSale, parseOffers, planSummary, takeParts, isFinished, Placing, attemptLife, Poller, recheckDelay, signInRecheck, pricePerOrn, progress, sellQuote, short, shown, statusOf, validAddress,
  type Order,
} from '../src/services/exchange.ts';
import { costOf, metAsks, offerSales } from '../src/services/market.ts';
import { sampleExchange } from '../src/preview/exchange.ts';

const offer = { orn: '1500', sol: '0.33', ornTotal: '3000', solTotal: '0.66' };

test('amounts are exact, positive and nine decimals', () => {
  assert.equal(amount('0.5'), 500_000_000n);
  assert.equal(amount(' 1,250.000000001 '), 1_250_000_000_001n);
  for (const bad of ['', '0', '0.0', '-1', 'abc', '1.2.3', '1.0000000001']) assert.equal(amount(bad), null, bad);
  assert.equal(shown('1250.5'), '1,250.5');
  assert.equal(shown(null), '—');
});

test('price per ORN divides SOL by ORN without rounding errors', () => {
  assert.equal(pricePerOrn(amount('4200'), amount('0.84')), '0.0002');
  assert.equal(pricePerOrn(amount('3'), amount('1')), '0.333333');
  assert.equal(pricePerOrn(amount('1000000000'), amount('1')), '0.000000001');
  assert.equal(pricePerOrn(null, amount('1')), null);
  assert.equal(short(1_234_567_891n), '1.234567');
});

test('a part sold into a buy order must be worth the minimum and leave the minimum', () => {
  // 1500 ORN for 0.33 SOL: 0.001 SOL is about 4.55 ORN.
  const min = '0.001';
  const all = sellQuote(offer, '1500', min);
  assert.equal(all.problem, undefined);
  assert.equal(all.whole, true);
  assert.equal(all.sol, 330_000_000n);
  const part = sellQuote(offer, '750', min);
  assert.equal(part.problem, undefined);
  assert.equal(part.sol, 330_000_000n / 2n);
  assert.equal(sellQuote(offer, '1', min).problem, 'least');
  assert.equal(sellQuote(offer, '1499.5', min).problem, 'leaves');
  assert.equal(sellQuote(offer, '1501', min).problem, 'more');
  assert.equal(sellQuote(offer, 'x', min).problem, 'amount');
  assert.equal(sellQuote(offer, '10', min, '5').problem, 'balance');
  assert.equal(sellQuote(offer, '10', min, '50').problem, undefined);
  // The edges: exactly the smallest worth, and what leaves exactly the minimum.
  const edge = sellQuote(offer, '4.545454546', min);
  assert.equal(edge.problem, undefined);
  assert.ok(edge.least! <= 4_545_454_546n);
  assert.ok(edge.most! < 1_500_000_000_000n);
  assert.equal(sellQuote(offer, plainUnits(edge.most! + 1_000_000n), min).problem, 'leaves');
});

function plainUnits(units: bigint) {
  return String(units / 1_000_000_000n) + '.' + String(units % 1_000_000_000n).padStart(9, '0');
}

test('a tiny order can only be sold whole', () => {
  const small = { orn: '10', sol: '0.0015', ornTotal: '10', solTotal: '0.0015' };
  const part = sellQuote(small, '5', '0.001');
  assert.equal(part.problem, 'whole');
  assert.equal(sellQuote(small, '10', '0.001').problem, undefined);
});

test('a buy order checks the amounts and the limits', () => {
  assert.equal(buyProblem('', '', '25', '0.001'), null);
  assert.equal(buyProblem('abc', '1', '25', '0.001'), 'amount');
  assert.equal(buyProblem('100', 'abc', '25', '0.001'), 'price');
  assert.equal(buyProblem('100', '25.000000001', '25', '0.001'), 'big');
  assert.equal(buyProblem('100', '25', '25', '0.001'), null);
  assert.equal(buyProblem('100', '0.0009', '25', '0.001'), 'small');
});

test('addresses are base58 of the right length', () => {
  assert.equal(validAddress('7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU'), true);
  assert.equal(validAddress('0OIl' + 'a'.repeat(30)), false);
  assert.equal(validAddress('short'), false);
  assert.equal(validAddress('sample-me'), false);
  assert.equal(validAddress('sample-me', true), true);
});

const order = (fields: Partial<Order>): Order => ({
  id: 'x', role: 'buy', stage: 'pay', orn: '1000', sol: '1', ornBought: null, payAddress: null, payAmount: null, payLink: null,
  arrived: null, refund: null, payout: null, expiry: null, created: 0, cancelledWhy: null, problem: null, needsApproval: false,
  canCancel: false, finished: false, other: null, sentSig: null, ...fields,
});

test('stages read as the three steps a buyer sees', () => {
  assert.equal(statusOf(order({ stage: 'pay' })), 'waiting');
  assert.equal(statusOf(order({ stage: 'opening' })), 'locking');
  assert.equal(statusOf(order({ stage: 'registering' })), 'locking');
  assert.equal(statusOf(order({ stage: 'open' })), 'live');
  assert.equal(statusOf(order({ role: 'sell', stage: 'locking' })), 'sending');
  assert.equal(isFinished(order({ stage: 'done' })), true);
  assert.equal(isFinished(order({ stage: 'open' })), false);
  assert.equal(progress(order({ ornBought: '250' })), 25);
  assert.equal(progress(order({ ornBought: '5000' })), 100);
  assert.equal(progress(order({})), 0);
});

test('polling never overlaps and skips while hidden', async () => {
  let running = 0, peak = 0, runs = 0, release: () => void = () => {};
  const poller = new Poller(async () => {
    runs++; running++; peak = Math.max(peak, running);
    await new Promise<void>(resolve => { release = resolve; });
    running--;
  }, 60_000);
  const first = poller.tick();
  assert.equal(await poller.tick(), false);
  assert.equal(await poller.tick(), false);
  release();
  assert.equal(await first, true);
  assert.equal(runs, 1);
  assert.equal(peak, 1);
  const second = poller.tick();
  release();
  await second;
  assert.equal(runs, 2);
  let hidden = true;
  const quiet = new Poller(async () => { runs++; }, 60_000, () => hidden);
  assert.equal(await quiet.tick(), false);
  hidden = false;
  assert.equal(await quiet.tick(), true);
  // A failing read frees the poller for the next one.
  const failing = new Poller(async () => { throw 'boom'; }, 60_000);
  assert.equal(await failing.tick(), true);
  assert.equal(await failing.tick(), true);
});

test('the preview exchange takes an order from payment to live', async () => {
  const exchange = sampleExchange();
  const book = await exchange.book();
  assert.equal(book.offers.length > 0, true);
  const made = await exchange.buy('100', '0.02', 'sample-me', null);
  let stage = '';
  for (let i = 0; i < 6; i++) stage = (await exchange.mine()).orders.find(o => o.id === made.id)!.stage;
  assert.equal(stage, 'open');
  await exchange.cancel(made.id);
  assert.equal((await exchange.mine()).orders.find(o => o.id === made.id)!.stage, 'cancelled');
});

test('the preview exchange serves the market the Exchange screen reads', async () => {
  const exchange = sampleExchange();
  const sells = await exchange.market('swaps?coins=sol&sides=sell') as { offers: unknown[]; solana: Record<string, number> };
  assert.equal(sells.offers.length > 0, true);
  assert.equal(typeof sells.solana.usd, 'number');
  const page = await exchange.market('swaps/history') as { swaps: { at: number }[]; more: boolean };
  assert.equal(page.swaps.length, 30);
  assert.equal(page.more, true);
  const before = page.swaps[page.swaps.length - 1]!.at;
  const next = await exchange.market('swaps/history?before=' + before) as { swaps: { at: number }[] };
  assert.equal(next.swaps.every(x => x.at < before), true);
});

test('a signed-out exchange looks again within seconds, a signed-in one leaves it to the normal poll', () => {
  assert.equal(recheckDelay(false), signInRecheck);
  assert.ok(signInRecheck <= 5_000);
  assert.equal(recheckDelay(true), null);
});

test('a limit buy meets the offers at its price or cheaper, never own or absent sellers', async () => {
  const list = await sampleExchange().offers();
  assert.deepEqual(metAsks(list, price => price <= 0.00412).map(o => o.id), [201, 203, 205]);
  assert.deepEqual(metAsks(list, () => false), []);
  // Each offer at its own price, not all at the limit.
  const met = metAsks(list, price => price <= 0.00412);
  const { sol, parts } = costOf(met, 1_000);
  assert.ok(Math.abs(sol - (300 * 0.00396 + 700 * 0.00403)) < 1e-9);
  assert.equal(parts, 2);
  assert.deepEqual(costOf(met, 0), { sol: 0, parts: 0 });
  const sales = offerSales(list);
  assert.equal(sales.find(x => x.id === 204)!.mine, true);
  assert.equal(sales.find(x => x.id === 202), undefined); // an away seller is not on the book
});

test('a buy plan sums its parts and a take runs them in turn', async () => {
  const service = sampleExchange();
  const plan = await service.planBuy('orn', '500', '0.00405');
  assert.deepEqual(plan.parts.map(p => p.offer), [201, 203]);
  assert.equal(plan.orn, '500');
  const sum = planSummary(plan)!;
  assert.equal(sum.parts, 2);
  assert.ok(Math.abs(sum.sol - (300 * 0.00396 + 200 * 0.00403)) < 1e-9);
  assert.equal(planSummary({ parts: [], orn: '0', sol: '0', capped: false }), null);
  const taken = await takeParts(service, plan.parts, 'sample-refund');
  assert.equal(taken.taken.length, 2);
  assert.equal(taken.error, undefined);
  const bySol = await service.planBuy('sol', '1');
  assert.equal(bySol.parts[0]!.offer, 201);
  assert.ok(Number(bySol.sol) <= 1 + 1e-9);
  const failing = await takeParts({ takeOffer: async () => { throw 'gone'; } }, plan.parts, 'x');
  assert.deepEqual([failing.taken.length, failing.error], [0, 'gone']);
});

test('posting and withdrawing an offer shows in the list', async () => {
  const service = sampleExchange();
  const own = async () => (await service.offers()).filter(o => o.mine);
  const before = await own();
  await service.postOffer('100', '0.4', 'sample-me', null);
  const posted = (await own()).filter(o => !before.some(b => b.id === o.id));
  assert.deepEqual(posted.map(o => [o.orn, o.sol]), [['100', '0.4']]);
  await service.cancelOffer(posted[0]!.id, null);
  assert.deepEqual((await own()).map(o => o.id), before.map(o => o.id));
});

test('a locked sell order says where its ORN stand, and sells with its wallet closed', () => {
  const [locked, plain, away] = parseOffers([
    { id: 1, mine: true, locked: true, stage: 'locking', offline: true }, { id: 2, mine: true, offline: false }, { id: 3, offline: true },
  ]);
  assert.deepEqual([locked!.offline, plain!.offline, away!.offline], [false, false, true]);
  assert.deepEqual(parseOffers(null), []);
  assert.deepEqual([offerSale(locked!), offerSale(plain!), offerSale({ ...plain!, locked: true })], ['locking', undefined, 'open']);
  const sale = (more: Partial<Order>) => order({ id: 'offer-1', kind: 'offer', role: 'sell', offer: 1, locked: true, ...more });
  for (const stage of ['locking', 'open', 'returning']) assert.equal(orderSale(sale({ stage }), []), stage);
  // Its own word comes before the board's, which can be a moment behind.
  assert.equal(orderSale(sale({ stage: 'open' }), [locked!]), 'open');
  // What someone is paying for is a trade; a finished one, a buy and an unlocked one have no such stage.
  assert.equal(orderSale(sale({ stage: 'paying' }), []), undefined);
  assert.equal(orderSale(sale({ stage: 'open', finished: true }), []), undefined);
  assert.equal(orderSale(sale({ stage: 'open', role: 'buy' }), []), undefined);
  assert.equal(orderSale(sale({ stage: 'open', locked: false, offer: 2 }), [plain!]), undefined);
});

test('a trade page follows a taken offer from its board id to its swap id', () => {
  const taken = order({ id: 'offer-155', kind: 'offer', offer: 155, stage: 'waiting' });
  const swap = order({ id: 'bcbd17', kind: 'offer', offer: 155, stage: 'pay' });
  assert.equal(findOrder([taken], 'offer-155')?.id, 'offer-155');
  assert.equal(findOrder([swap], 'offer-155')?.id, 'bcbd17');
  assert.equal(findOrder([swap], 'bcbd17')?.id, 'bcbd17');
  assert.equal(findOrder([order({ id: 'x', kind: 'book', offer: 155 })], 'offer-155'), undefined);
  assert.equal(findOrder([], undefined), undefined);
});

test('a market buy goes on past a part that fails and spends what it left on other offers', async () => {
  const asked: number[] = [];
  const service = {
    takeOffer: async (offer: number, orn: string) => {
      asked.push(offer);
      if (offer === 2) throw new Error('Someone else took this offer first.');
      return { id: 'offer-' + offer, payAddress: '', payLink: '', sol: offer === 1 ? '0.1' : '0.2', payAmount: '', orn };
    },
  };
  const part = (offer: number, sol = '0.1') => ({ offer, orn: '10', sol, seller: '' });
  let missedSeen = 0;
  const { taken, error } = await takeParts(service, [part(1), part(2, '0.25')], '', null, async (skip, missed) => {
    missedSeen = missed;
    return [part(2), part(3)].filter(p => !skip.has(p.offer));
  });
  assert.deepEqual(asked, [1, 2, 3]);
  assert.deepEqual(taken.map(t => t.id), ['offer-1', 'offer-3']);
  // As 1.x: only what the failed part would have cost is spent again.
  assert.equal(missedSeen, 0.25);
  assert.equal(error, undefined);
  // Never above the dearest price planned.
  assert.equal(ceilingOf([part(1, '0.1'), part(2, '0.3')]), 0.03);
});

test('a take whose answer was lost is never bought again elsewhere', async () => {
  // It may have gone through: the wallet pays it when the board shows it.
  const asked: number[] = [];
  const service = {
    takeOffer: async (offer: number, orn: string) => {
      asked.push(offer);
      if (offer === 2) throw new Error("Orien Network can't be reached. Check your internet connection.");
      return { id: 'offer-' + offer, payAddress: '', payLink: '', sol: '0.1', payAmount: '', orn };
    },
  };
  const part = (offer: number) => ({ offer, orn: '10', sol: '0.1', seller: '' });
  let againAsked = false;
  const { taken, error } = await takeParts(service as never, [part(1), part(2)], '', null, async () => { againAsked = true; return [part(3)]; });
  assert.deepEqual(asked, [1, 2]);
  assert.equal(againAsked, false);
  assert.equal(taken.length, 1);
  assert.ok(error, 'said, so the person knows');
});

test('each part is bought at the price shown for it, and a changed price is said, never bought around', async () => {
  const told: string[][] = [];
  const service = {
    takeOffer: async (offer: number, orn: string, sol: string) => {
      told.push([String(offer), orn, sol]);
      if (offer === 2) throw 'The price just changed. Look at it again before you buy.';
      if (offer === 3) throw 'Someone just bought part of this order, so less of it is left. Look at it again before you buy.';
      return { id: 'offer-' + offer, payAddress: '', payLink: '', sol, payAmount: '', orn };
    },
  };
  const parts = [{ offer: 1, orn: '10', sol: '0.1', seller: '' }, { offer: 2, orn: '20', sol: '0.23', seller: '' }, { offer: 3, orn: '5', sol: '0.06', seller: '' }];
  let againAsked = false;
  const { taken, error } = await takeParts(service as never, parts, '', null, async () => { againAsked = true; return []; });
  assert.deepEqual(told, [['1', '10', '0.1'], ['2', '20', '0.23'], ['3', '5', '0.06']]);
  assert.equal(taken.length, 1);
  assert.equal(againAsked, false);
  assert.match(String(error), /Look at it again/);
});

test('a market buy stops at once when the wallet needs its password', async () => {
  const asked: number[] = [];
  const service = { takeOffer: async (offer: number) => { asked.push(offer); throw new Error('password: needed'); } };
  const part = (offer: number) => ({ offer, orn: '10', sol: '0.1', seller: '' });
  const { taken, error } = await takeParts(service as never, [part(1), part(2)], '');
  assert.deepEqual(asked, [1]);
  assert.equal(taken.length, 0);
  assert.ok(error);
});

test('Cancel asks once, says "Cancelling…" while it runs and "Cancelled" at once', async () => {
  const { idle, cancelButton, cancelStatus, tapCancel } = await import('../src/features/exchange/cancelling.ts');
  let state = idle();
  const get = () => state;
  const set = (next: typeof state) => { state = next; };
  assert.deepEqual(cancelButton(state, 'b1', 'Cancel'), { label: 'Cancel', disabled: false });
  await tapCancel(get, 'b1', async () => { throw new Error('not yet'); }, set);
  assert.equal(cancelButton(state, 'b1', 'Cancel')?.label, 'Tap again to cancel', 'the first tap only asks');
  let finish!: () => void;
  const running = tapCancel(get, 'b1', () => new Promise<void>(done => { finish = done; }), set);
  assert.deepEqual(cancelButton(state, 'b1', 'Cancel'), { label: 'Cancelling…', disabled: true });
  assert.deepEqual(cancelButton(state, 'b2', 'Cancel'), { label: 'Cancel', disabled: false }, 'the others can be cancelled meanwhile');
  finish();
  assert.equal(await running, null);
  assert.equal(cancelButton(state, 'b1', 'Cancel'), null, 'no button once cancelled');
  assert.equal(cancelStatus(state, 'b1', 'open'), 'Cancelling…', 'said before the list catches up');
  assert.equal(cancelStatus(state, 'b1', 'cancelling'), 'Cancelling…', 'not Cancelled while Solana finishes it');
  assert.equal(cancelStatus(state, 'b1', 'cancelled'), null, 'the list says it itself');
  assert.equal(cancelStatus(state, 'b1', 'done'), null, 'filled first: the list says so');
  // A failure says why and leaves the order as it was.
  await tapCancel(get, 'b2', async () => {}, set);
  const why = await tapCancel(get, 'b2', async () => { throw new Error('A seller is filling part of this order right now.'); }, set);
  assert.match(why ?? '', /filling/);
  assert.deepEqual(cancelButton(state, 'b2', 'Cancel'), { label: 'Cancel', disabled: false });
  assert.equal(cancelStatus(state, 'b2', 'open'), null);
});

test('several orders are cancelled at once, each with its own outcome', async () => {
  const { idle, cancelButton, cancelStatus, stopAsking, tapCancel } = await import('../src/features/exchange/cancelling.ts');
  let state = idle();
  const get = () => state;
  const set = (next: typeof state) => { state = next; };
  const sent: string[] = [];
  const ends: Record<string, { ok(): void; fail(why: Error): void }> = {};
  const cancel = (id: string) => () => new Promise<void>((ok, fail) => { sent.push(id); ends[id] = { ok, fail }; });
  const start = async (id: string) => { await tapCancel(get, id, cancel(id), set); return { ran: tapCancel(get, id, cancel(id), set) }; };
  const first = await start('b1');
  const second = await start('b2');
  const third = await start('b3');
  await tapCancel(get, 'b1', cancel('b1'), set);
  await tapCancel(get, 'b1', cancel('b1'), set);
  assert.deepEqual(sent, ['b1', 'b2', 'b3'], 'tapped again while it runs: not sent twice');
  await tapCancel(get, 'b4', cancel('b4'), set);
  // The last one ends first, one fails, and the fourth still waits for its second tap.
  ends.b3?.ok();
  assert.equal(await third.ran, null);
  ends.b2?.fail(new Error('A seller is filling part of this order right now.'));
  assert.match(await second.ran ?? '', /filling/);
  assert.equal(cancelButton(state, 'b1', 'Cancel')?.label, 'Cancelling…', 'still running');
  assert.deepEqual(cancelButton(state, 'b2', 'Cancel'), { label: 'Cancel', disabled: false }, 'can be tried again');
  assert.equal(cancelStatus(state, 'b3', 'open'), 'Cancelling…');
  assert.equal(cancelButton(state, 'b4', 'Cancel')?.label, 'Tap again to cancel');
  state = stopAsking(state, 'b1');
  assert.equal(cancelButton(state, 'b4', 'Cancel')?.label, 'Tap again to cancel', "another's button losing focus changes nothing");
  state = stopAsking(state, 'b4');
  assert.equal(cancelButton(state, 'b4', 'Cancel')?.label, 'Cancel');
  ends.b1?.ok();
  assert.equal(await first.ran, null);
  assert.deepEqual([state.working, state.done], [[], ['b3', 'b1']]);
});

test('a re-buy ceiling reads shown amounts with thousands commas', () => {
  const ceiling = ceilingOf([
    { offer: 1, orn: '1,500', sol: '3', seller: 'a' },
    { offer: 2, orn: '2,000', sol: '5', seller: 'b' },
  ]);
  assert.ok(Math.abs(ceiling - 0.0025) < 1e-12, String(ceiling));
  assert.equal(ceilingOf([{ offer: 1, orn: '0', sol: '1', seller: 'a' }]), 1e9, 'never divides by nothing');
});

test('a buy that gets less than asked says why', () => {
  assert.equal(cappedReason('small'), 'The rest is under 0.01 SOL, the smallest buy from one offer.');
  assert.equal(cappedReason('parts'), 'One buy takes at most 5 offers. Buy again for the rest.');
  assert.equal(cappedReason('limit'), 'The other sell offers are above your price limit.');
  assert.equal(cappedReason('book'), "That's all the sell offers have right now.");
  assert.equal(cappedReason(null), 'Only part of this can be bought right now.');
});

test('a cancelled take says Cancelled and what happened to the SOL', async () => {
  const { stageLine } = await import('../src/features/exchange/copy.ts');
  const t = (key: string) => key;
  const d = { t, format: (key: string, ...v: unknown[]) => key.replace(/\{(\d+)\}/g, (_, i) => String(v[Number(i)])), pack: { labels: {} }, language: 'en' } as never;
  const order = { id: 'offer-159', kind: 'offer', role: 'buy', stage: 'cancelled', orn: '28.69', sol: '0.057', stageText: 'Cancelled. No SOL was paid.' } as never;
  assert.equal(stageLine(order, d), 'Cancelled. No SOL was paid.');
  const said = (fields: Partial<Order>) => stageLine({ ...(order as Order), ...fields }, d, true);
  const changed = 'The price changed before anything was paid, so nothing was bought.';
  assert.equal(said({ stageText: changed }), changed);
});

test('an old sell order off the Exchange says why, and one the Market took down is cancelled', async () => {
  const { stageLine } = await import('../src/features/exchange/copy.ts');
  const t = (key: string) => key;
  const d = { t, format: (key: string) => key, pack: { labels: {} }, language: 'en' } as never;
  const row = (stage: string, stageText: string, short = false) => stageLine({ id: 'offer-5', kind: 'offer', role: 'sell', stage, orn: '50', sol: '1', stageText } as never, d, short);
  const off = "Off the Exchange, because this wallet's ORN are locked for a newer sell order. You can cancel this one.";
  const down = 'Cancelled. It is off the Exchange, and none of its ORN were locked.';
  assert.deepEqual([row('open', off), row('cancelled', down)], [off, down]);
  assert.deepEqual([row('open', off, true), row('cancelled', down, true)], ['Not on the order book right now', down]);
  assert.match(row('open', 'On the swap board. A buyer can take it while Orien Wallet is running.'), /while Orien Wallet is running/);
});

test('a buy order pressed twice is placed once, and nothing is tried again by itself', async () => {
  const asked: string[] = [];
  let answer: { ok: (made: { id: string }) => void; no: (why: string) => void } | undefined;
  let clock = 0;
  const placing = new Placing({ buy: (_orn, _sol, _refund, _password, request) => {
    asked.push(request!);
    return new Promise((ok, no) => { answer = { ok, no }; });
  } }, () => clock);
  const press = (orn = '1000') => placing.buy(orn, '0.0948', 'me', null);

  // Twice while it is being placed: asked for once.
  const first = press(), second = press();
  assert.equal(asked.length, 1);
  answer!.no('Order not placed.');
  await assert.rejects(async () => { try { await first; } catch (e) { throw new Error(String(e)); } }, /Order not placed/);
  await second.catch(() => {});
  assert.equal(asked.length, 1);

  // Pressed again after the failure: the same order's name, so it can't be a second one.
  const again = press();
  assert.equal(asked.length, 2);
  assert.equal(asked[1], asked[0]);
  answer!.ok({ id: 'a' });
  assert.deepEqual(await again, { id: 'a' });

  // Placed: the next press is a new order, and so is one of another size, or much later.
  const next = press();
  assert.notEqual(asked[2], asked[0]);
  answer!.no('x'); await next.catch(() => {});
  const other = press('500');
  assert.notEqual(asked[3], asked[2]);
  answer!.no('x'); await other.catch(() => {});
  clock += attemptLife + 1;
  const late = press('500');
  assert.notEqual(asked[4], asked[3]);
  answer!.ok({ id: 'b' }); await late;
});
