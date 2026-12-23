import type { Book, BuyPart, Offer, OrienExchange, Order, Sellable, SellOffer } from '../services/exchange.ts';

// Synthetic market and orders for the stand-alone preview. Nothing is signed
// or sent; an order advances each time the list is read, as the real one does.
const now = () => Math.floor(Date.now() / 1000);
const fake = (seed: string) => ('sample-' + seed).padEnd(44, 'x');
const UNIT = 1e9;
const rates = {
  usd: 148.2, eur: 136.4, gbp: 116.9, cad: 204.1, aud: 225.3, jpy: 22_410, inr: 12_450, brl: 818, mxn: 2_720, chf: 131.2,
  cny: 1_065, krw: 204_300, try: 6_410, ngn: 228_000, php: 8_650, idr: 2_360_000, zar: 2_660, sgd: 198.4, hkd: 1_155,
};

// Finished trades, one every few hours for about eleven days, the price
// wandering around 0.0039 SOL for one ORN. The same each time.
function trades() {
  const out: { orn: number; coin: 'sol'; lamports: number; usd: number; at: number }[] = [];
  const start = now() - 3600 * 0.5;
  for (let i = 0; i < 96; i++) {
    const at = start - i * 10_800 - (i * 977) % 2400;
    const price = 0.0039 * (1 + 0.16 * Math.sin((95 - i) / 8.5 - 11.17) + 0.05 * Math.sin(i * 2.3));
    const orn = 40 + Math.round(((i * 7919) % 460) / 10) * 10;
    const lamports = Math.round(orn * price * UNIT);
    out.push({ orn: orn * UNIT, coin: 'sol', lamports, usd: lamports / UNIT * rates.usd, at });
  }
  return out;
}

// What a sell order locks on top of its ORN for fees.
const listable = (orn: number) => Math.max(0, Math.floor((orn - 65 * 0.000065) / 1.001 * UNIT) / UNIT);

/** `placing` ('go' or 'slow'): orders on their way to the book, one at each step. With 'live' they go on to it by themselves, the orders answering slowly. */
export function sampleExchange(open = true, balance: () => string | null = () => null, placing: string | null = null): OrienExchange {
  const buyOrder = (id: number, name: string | null, orn: number, price: number, mine = false, total = orn): Offer => {
    const sol = orn * price, solTotal = total * price;
    return {
      id, seller: fake('buyer' + id), name, orn: String(orn), sol: String(+sol.toFixed(9)), ornTotal: String(total),
      solTotal: String(+solTotal.toFixed(9)), price: String(price), orderPubkey: fake('order' + id), expiry: now() + 86_400, mine,
    };
  };
  // Many of one's own, some of the same size at prices close together.
  const ownBuys: [id: number, orn: number, price: number][] = [[11, 1000, 0.00374], [12, 600, 0.003735], [13, 500, 0.00365], [14, 1000, 0.00358], [15, 2000, 0.00345], [16, 500, 0.0031]];
  const book: Book = {
    open, signedIn: true, solUsd: rates.usd, maxOrderSol: '25', minPartSol: '0.01', fillerReady: true,
    offers: [
      buyOrder(1, 'Mira Lin', 800, 0.00383),
      buyOrder(2, 'Northstar', 1500, 0.00379, false, 3000),
      buyOrder(3, null, 300, 0.00376),
      buyOrder(4, 'Kestrel', 1200, 0.00372),
      buyOrder(5, 'Odile', 500, 0.00368),
      buyOrder(6, null, 2600, 0.00361),
      buyOrder(7, 'Basalt', 900, 0.00355),
      buyOrder(8, 'Vesper', 400, 0.00349),
      buyOrder(9, 'You', 250, 0.0034, true),
      buyOrder(10, 'You', 400, 0.0033, true, 600),
      ...ownBuys.map(([id, orn, price]) => buyOrder(id, 'You', orn, price, true)),
    ],
  };
  const sells = [
    [101, 'Halcyon', 300, 0.00396], [102, null, 120, 0.00399], [103, 'Tern', 800, 0.00403], [104, 'Linden', 450, 0.00408],
    [105, 'Quill', 1_100, 0.00412], [106, null, 200, 0.00419], [107, 'Rook', 650, 0.00427], [108, 'Sable', 1_800, 0.00436],
  ].map(([id, name, orn, price]) => ({
    id, seller_name: name, orn: (orn as number) * UNIT, lamports: Math.round((orn as number) * (price as number) * UNIT),
    coin: 'sol', side: 'sell', seller_online: true,
  }));
  const history = trades();
  // The day's trades goal, one trade short; finishing a sample sale reaches it.
  const goal = { claimed: false, streak: 3, target: 3, reward: 10,
    trades: history.slice(0, 2).reverse().map(({ orn, lamports, at }) => ({ orn, lamports, at: Math.floor(at) })) };
  const goalPage = () => {
    const met = goal.trades.length >= goal.target;
    return { on: true, goal: goal.target, reward: goal.reward, min_lamports: 0.05 * UNIT, count: goal.trades.length, trades: [...goal.trades], met,
      streak: goal.streak + (met ? 1 : 0), week: [false, false, false, true, true, true, met], ends: (Math.floor(now() / 86_400) + 1) * 86_400, now: now(),
      signed_in: true, claimed: goal.claimed, can_claim: met && !goal.claimed, reason: null };
  };
  const finished = (order: Order) => {
    order.stage = 'done'; order.finished = true; order.needsApproval = false;
    goal.trades.push({ orn: units(order.orn), lamports: units(order.sol), at: now() });
  };
  const standing: SellOffer[] = [
    [201, 'Halcyon', 300, 0.00396, false, false], [202, 'Mira Lin', 120, 0.00399, false, true], [203, 'Tern', 800, 0.00403, false, false],
    [204, 'You', 450, 0.00408, true, false], [205, 'Quill', 1_100, 0.00412, false, false], [206, 'Rook', 650, 0.00427, false, false],
    [207, 'Sable', 1_800, 0.00436, false, false], [208, 'Basalt', 700, 0.00445, false, false],
  ].map(([id, seller, orn, price, mine, offline]): SellOffer => ({
    id: id as number, seller: seller as string, orn: String(orn), sol: String(+((orn as number) * (price as number)).toFixed(9)),
    price: String(price), mine: mine as boolean, offline: offline as boolean, min: '0.01', locked: !offline,
    ...(mine ? { stage: 'open' } : {}),
  }));
  const saleText = { locking: 'Locking your ORN. It is on the Exchange in a moment.',
    open: 'On the Exchange. Your ORN are locked until they sell or you cancel. You can close the wallet.', returning: 'Cancelled. Your ORN come back in a moment.' };
  // The sample wallet's other sell orders: one just placed, one just cancelled. Neither is on the book.
  const own = (id: number, orn: number, price: number, stage: SellOffer['stage']): SellOffer =>
    ({ id, seller: 'You', orn: String(orn), sol: String(+(orn * price).toFixed(9)), price: String(price), mine: true, offline: false, min: '0.01', locked: true, stage });
  standing.push(own(209, 300, 0.0042, 'locking'), own(210, 120, 0.0044, 'returning'));

  // Both sides as the Market lists them, for cards shared in chats and Community (exchange/share.ts).
  // The sample viewer is account 1 (preview/messages.ts).
  const units = (text: string) => Math.round(Number(text) * UNIT);
  const board = () => [
    ...standing.filter(o => (o.stage ?? 'open') === 'open').map(o => ({
      id: o.id, side: 'sell', coin: 'sol', state: 'open', seller: o.mine ? 1 : 1000 + o.id, seller_name: o.mine ? 'rowan' : o.seller, seller_picture: null,
      seller_done: 3, seller_online: !o.offline, orn: units(o.orn), lamports: units(o.sol), sats: 0, created: now() - 7200, parent: null,
    })),
    ...book.offers.map(o => ({
      id: o.id, side: 'buy', coin: 'sol', state: 'open', book: true, funded: true, parts: true, seller: o.mine ? 1 : 2000 + o.id,
      seller_name: o.mine ? 'rowan' : o.name ?? 'kai', seller_picture: null, seller_done: 1, seller_online: true, orn: units(o.orn), lamports: units(o.sol),
      orn_total: units(o.ornTotal), lamports_total: units(o.solTotal), sats: 0, created: now() - 7200, expiry: o.expiry, order_pubkey: o.orderPubkey,
    })),
  ];

  let sampleRecovered: { sol: string; to: string } | null = null;
  const base = {
    arrived: null, payAddress: null, payAmount: null, payLink: null, refund: fake('me'), payout: null, expiry: null,
    cancelledWhy: null, problem: null, needsApproval: false, canCancel: false, finished: false, other: null, sentSig: null,
    ornBought: null,
  } satisfies Partial<Order>;
  const orders: Order[] = [
    { ...base, id: 'sample-buy-pay', role: 'buy', stage: 'pay', orn: '420', sol: '1.3052', created: now() - 600,
      payAddress: fake('paybuy'), payAmount: '1.3052', expiry: now() + 1500, canCancel: true },
    { ...base, id: 'sample-take-paying', kind: 'offer', offer: 41, role: 'buy', stage: 'waiting', orn: '16.77', sol: '0.0335', fromWallet: true,
      payAmount: '0.034994', created: now() - 60, canCancel: true, other: 'Northstar',
      stageText: "Waiting for the seller's wallet to lock their ORN. Paying from your wallet; nothing to do." },
    { ...base, id: 'sample-take-short', kind: 'offer', offer: 42, role: 'buy', stage: 'pay', orn: '40', sol: '0.08', shortBy: '0.012',
      payAddress: fake('me'), payAmount: '0.012', created: now() - 120, other: 'Mira Lin',
      stageText: "This wallet's Solana balance is 0.012 SOL short. Add it to this wallet's Solana address and this app pays by itself." },
    { ...base, id: 'sample-offer-locking', kind: 'offer', offer: 43, role: 'sell', stage: 'locking', orn: '25', sol: '0.05', payout: fake('me'),
      created: now() - 30, stageText: 'A buyer took your offer. Locking your ORN for them; nothing to do.' },
    // Sell orders with their ORN locked, one at each stage.
    ...standing.filter(o => o.mine).map((o): Order => ({ ...base, id: 'offer-' + o.id, kind: 'offer', offer: o.id, role: 'sell', stage: o.stage!, locked: true,
      orn: o.orn, sol: o.sol, payout: fake('me'), created: now() - (o.stage === 'open' ? 7200 : 15), canCancel: o.stage !== 'returning', stageText: saleText[o.stage!] })),
    // Most of it came; the last seller's wallet never sent.
    { ...base, id: 'sample-buy-held', role: 'buy', stage: 'settling', serverId: 24, orn: '500', sol: '1.945', ornBought: '395.3144', arrived: '1.945', created: now() - 5400,
      parts: [{ orn: '104.6856', sol: '0.407227', since: now() - 2700, sendBy: now() - 900, backAt: now() + 11_700, state: 'waiting' }] },
    // Just taken; the rest is still in the book.
    { ...base, id: 'sample-buy-taking', role: 'buy', stage: 'settling', serverId: 12, orn: '1000', sol: '3.735', ornBought: '150', arrived: '3.735', created: now() - 7 * 3600,
      parts: [{ orn: '250', sol: '0.93375', since: now() - 20, sendBy: now() + 1780, backAt: now() + 14_380, state: 'waiting' }] },
    { ...base, id: 'sample-buy-part', role: 'buy', stage: 'open', serverId: 10, orn: '600', sol: '1.98', ornBought: '200', arrived: '1.98',
      created: now() - 3 * 3600, canCancel: true },
    { ...base, id: 'sample-buy-live', role: 'buy', stage: 'open', serverId: 9, orn: '250', sol: '0.85', arrived: '0.85', created: now() - 5 * 3600, canCancel: true },
    ...ownBuys.filter(([id]) => id !== 12).map(([serverId, orn, price]): Order => ({ ...base, id: 'sample-buy-own' + serverId, role: 'buy', stage: 'open', serverId, orn: String(orn),
      sol: String(+(orn * price).toFixed(9)), arrived: String(+(orn * price).toFixed(9)), created: now() - (6 + serverId % 4) * 3600, canCancel: true })),
    { ...base, id: 'sample-sell-lock', role: 'sell', stage: 'locking', orn: '250', sol: '0.93', payout: fake('me'), created: now() - 40,
      other: 'Northstar', parts: [{ orn: '250', sol: '0.93', since: now() - 40, sendBy: now() + 1760, backAt: now() + 14_360, state: 'waiting' }] },
    { ...base, id: 'sample-sell-settle', role: 'sell', stage: 'reporting', orn: '80', sol: '0.3', payout: fake('me'), created: now() - 90, other: 'Mira Lin',
      parts: [{ orn: '80', sol: '0.3', since: now() - 90, sendBy: now() + 1710, backAt: now() + 14_310, state: 'sent' }] },
    { ...base, id: 'sample-buy-done', role: 'buy', stage: 'done', orn: '300', sol: '0.93', ornBought: '300', arrived: '0.93', finished: true,
      created: now() - 86_400 },
    { ...base, id: 'sample-sell-done', role: 'sell', stage: 'done', orn: '50', sol: '0.16', payout: fake('me'), finished: true, other: 'Mira Lin',
      created: now() - 86_400 * 2 },
    { ...base, id: 'sample-buy-stopped', role: 'buy', stage: 'cancelled', orn: '90', sol: '0.28', finished: true, created: now() - 86_400 * 3,
      cancelledWhy: 'You cancelled it.' },
  ];
  // Those on their way to the book, by themselves: not among trades under way.
  if (placing) standing.splice(standing.findIndex(o => o.stage === 'returning'), 1);
  if (placing) orders.splice(0, orders.length, ...orders.filter(o => o.finished || o.stage === 'open' || (o.locked && o.stage === 'locking')));
  if (placing === 'go' || placing === 'slow') {
    const late = placing === 'slow' ? 200 : 0;
    orders.unshift(...(['pay', 'opening', 'registering', 'open'] as const).map((stage, i): Order => ({ ...base, id: 'sample-placing-' + stage, role: 'buy', stage, fromWallet: true,
      orn: '900', sol: String([3.33, 3.24, 3.06, 2.97][i]), payAddress: fake('placing' + i), payAmount: '3.4', created: now() - late - [4, 14, 26, 31][i]!, canCancel: stage !== 'opening',
      ...(stage === 'open' ? { serverId: 40 } : {}) })));
  }
  const steps = new Map<string, number>();
  const stages = ['pay', 'pay', 'opening', 'registering', 'open'] as const;
  if (placing === 'live') for (const [i, sol] of [3.33, 3.24, 3.06].entries()) {
    const id = 'sample-placing-' + i;
    orders.unshift({ ...base, id, role: 'buy', stage: 'pay', fromWallet: true, orn: '900', sol: String(sol), payAddress: fake(id), payAmount: '3.4', created: now(), canCancel: true });
    steps.set(id, -i);
  }
  const listed = (order: Order) => {
    order.serverId = 50 + book.offers.length;
    const offer = buyOrder(order.serverId, 'You', Number(order.orn), +(Number(order.sol) / Number(order.orn)).toFixed(9), true);
    setTimeout(() => book.offers.push(offer), 1500);
  };
  const advance = () => {
    for (const order of orders) {
      const n = steps.get(order.id);
      if (n === undefined || order.role !== 'buy' || order.finished) continue;
      const next = Math.min(n + 1, stages.length - 1);
      steps.set(order.id, next);
      const was = order.stage;
      order.stage = stages[Math.max(0, next)]!;
      if (placing && order.stage === 'open' && was !== 'open') listed(order);
      if (order.stage === 'opening') order.arrived = order.payAmount;
      order.canCancel = order.stage === 'open' || order.stage === 'pay';
    }
  };
  return {
    async book() { return structuredClone(book); },
    async mine() {
      if (placing === 'live') await new Promise(done => setTimeout(done, 2500));
      advance();
      const recovered = sampleRecovered; sampleRecovered = null;
      return { signedIn: true, orders: structuredClone(orders), recovered };
    },
    async market(path) {
      const [page = '', query = ''] = path.split('?');
      if (page === 'swaps' && /sides=sell,buy/.test(query)) return { offers: board(), bitcoin: null, solana: { at: now(), ...rates }, max_order_lamports: 25 * UNIT };
      if (page === 'swaps') return { offers: sells, bitcoin: null, solana: { at: now(), ...rates }, max_order_lamports: 25 * UNIT };
      // Cards of orders that ended, one of each kind (preview/messages.ts shares some).
      if (page === 'swaps/history/orders') {
        const past: Record<string, unknown[]> = {
          'buy-31': ['filled', 1_500, 5.94, 1_500, 520, 70], 'sell-190': ['filled', 75, 0.2925, 75, 25.6, 1500],
          'buy-32': ['withdrawn', 1_000, 3.9, 400, 137, 86_400], 'sell-191': ['withdrawn', 250, 1, 0, 0, 0], 'buy-33': ['expired', 600, 2.2, 0, 0, 0],
          'sell-192': ['trading', 320, 1.28, 0, 0, 0], 'sell-193': ['refunded', 90, 0.36, 0, 0, 0], 'sell-194': ['joined', 90, 0.36, 0, 0, 0],
          'sell-195': ['open', 500, 2, 0, 0, 0], 'sell-205': ['open', 1_500, 6.18, 400, 137, 3600],
        };
        return { orders: (/of=(.*)/.exec(query)?.[1] ?? '').split(',').flatMap(name => {
          const [state, orn, lamports, filled, usd, ago] = past[name] as [string, number, number, number, number, number] ?? [];
          const [side, id] = name.split('-');
          return state ? [{ side, id: Number(id), state, orn: orn! * UNIT, lamports: lamports! * UNIT, filled: filled! * UNIT,
            filled_lamports: Math.round(filled! / orn! * lamports! * UNIT), usd: usd || null, at: ago ? now() - ago : null }] : [];
        }) };
      }
      if (page === 'swaps/history') {
        // The sample viewer's own: a few of everyone's.
        if (/mine=1/.test(query)) return { swaps: history.flatMap((x, i) => i % 7 === 1 || i % 7 === 2 ? [{ ...x, mine: i % 7 === 1 ? 'buy' : 'sell' }] : []) };
        const before = Number(/before=(\d+)/.exec(query)?.[1] ?? Infinity);
        const older = history.filter(x => x.at < before);
        return { last: history[0], swaps: older.slice(0, 30), more: older.length > 30 };
      }
      if (page === 'swaps/goal') return goalPage();
      return { swaps: [] };
    },
    async claimGoal() {
      if (goalPage().can_claim) goal.claimed = true;
      return goalPage();
    },
    async offers() { return structuredClone(standing); },
    async sellable(): Promise<Sellable> {
      const free = Number((balance() ?? '0').replaceAll(',', ''));
      const locked = free ? standing.filter(o => o.mine).reduce((sum, o) => sum + Number(o.orn), 0) : 0;
      return { free: String(free), locked: String(+locked.toFixed(9)), most: String(listable(free)) };
    },
    async postOffer(orn, sol) {
      await new Promise(done => setTimeout(done, 2500));
      const id = 300 + standing.length;
      standing.push(own(id, Number(orn), Number(sol) / Number(orn), 'open'));
      orders.unshift({ ...base, id: 'offer-' + id, kind: 'offer', offer: id, role: 'sell', stage: 'open', locked: true, orn, sol, payout: fake('me'), created: now(), canCancel: true,
        stageText: saleText.open });
    },
    async takeOffer(offerId, orn, sol, _refund, _password) {
      const found = standing.find(o => o.id === offerId);
      const id = 'sample-offer-' + (orders.length + 1);
      const payAddress = fake('payoffer' + id);
      orders.unshift({
        ...base, id, kind: 'offer', role: 'buy', stage: 'waiting', fromWallet: true, orn, sol, offer: offerId, payAmount: String(+(Number(sol) * 1.02).toFixed(9)),
        stageText: "Waiting for the seller's wallet to lock their ORN. Paying from your wallet; nothing to do.",
        expiry: now() + 1800, created: now(), canCancel: true, other: found?.seller ?? null,
      });
      return { id, paidFromWallet: true, payAddress, payLink: 'solana:' + payAddress + '?amount=' + sol, sol, payAmount: String(+(Number(sol) * 1.02).toFixed(9)), orn };
    },
    async cancelOffer(offerId) {
      const at = standing.findIndex(o => o.id === offerId && o.mine);
      if (at >= 0) standing.splice(at, 1);
    },
    async finishOffer(id) {
      const order = orders.find(o => o.id === id);
      if (order) finished(order);
    },
    async update() {},
    async planBuy(by, amountText, limit, offer?: number) {
      let left = Number(amountText);
      const cap = limit ? Number(limit) : Infinity;
      const parts: BuyPart[] = [];
      for (const o of [...standing].filter(x => !x.mine && !x.offline && (offer === undefined || x.id === offer)).sort((a, b) => Number(a.price) - Number(b.price))) {
        if (parts.length >= 5 || left <= 0 || Number(o.price) > cap * (1 + 1e-9)) break;
        const price = Number(o.price);
        const orn = Math.min(Number(o.orn), by === 'orn' ? left : left / price);
        if (orn <= 0) continue;
        parts.push({ offer: o.id, orn: String(+orn.toFixed(9)), sol: String(+(orn * price).toFixed(9)), seller: o.seller });
        left -= by === 'orn' ? orn : orn * price;
      }
      const orn = parts.reduce((n, p) => n + Number(p.orn), 0), sol = parts.reduce((n, p) => n + Number(p.sol), 0);
      return { parts, orn: String(+orn.toFixed(9)), sol: String(+sol.toFixed(9)), capped: left > 1e-9 };
    },
    async buy(orn, sol, refund) {
      const id = 'sample-buy-' + (orders.length + 1);
      orders.unshift({
        ...base, id, role: 'buy', stage: 'pay', orn, sol, payAddress: fake('pay' + id), payAmount: sol, refund,
        expiry: now() + 1800, created: now(), canCancel: true,
      });
      steps.set(id, 0);
      return { id };
    },
    async sell(serverId, orn, payout) {
      const found = book.offers.find(o => o.id === serverId);
      const id = 'sample-sell-' + (orders.length + 1);
      const sol = found ? String(+(Number(orn) * Number(found.price)).toFixed(9)) : '0';
      orders.unshift({ ...base, id, role: 'sell', stage: 'reporting', orn, sol, payout, created: now(), needsApproval: true, other: found?.name ?? null });
      return { id };
    },
    async cancel(id) {
      const order = orders.find(o => o.id === id);
      const offer = order?.locked ? standing.find(o => o.id === order.offer) : undefined;
      // The ORN come back a moment after the cancel.
      if (order && offer) {
        order.stage = offer.stage = 'returning'; order.canCancel = false; order.stageText = saleText.returning;
        setTimeout(() => { standing.splice(standing.indexOf(offer), 1); orders.splice(orders.indexOf(order), 1); }, 6000);
        return;
      }
      if (order) { order.stage = 'cancelled'; order.finished = true; order.canCancel = false; order.cancelledWhy = 'You cancelled it.'; }
    },
    async finish(id) {
      const order = orders.find(o => o.id === id)!;
      finished(order);
      return structuredClone(order);
    },
  };
}
