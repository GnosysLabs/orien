<script lang="ts">
  import { untrack } from 'svelte';
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { formatAmount } from '../../services/amount.ts';
  import {
    amount, buyProblem, cappedReason, ceilingOf, errorText, newBatch, planSummary, shown, sellQuote, takeParts, type BuyPlan,
  } from '../../services/exchange.ts';
  import {
    bestBuy, bookUnit, costOf, crosses, effective, fillTotals, metAsks, money as formatMoney, mostFills, offerPrice, ornText, plainNumber, rateOf,
    sellPlan, shareOf, solFromTyped, totalSol, typedFromSol, unitsOf, type Money, type Reach, type Row, type Side,
  } from '../../services/market.ts';
  import type { SwapCoin } from '../../services/payments.ts';
  import { plain, toUnits } from '../../services/staking.ts';
  import { exchangeFailure, LOCKS } from './copy.ts';
  import type { ExchangeSession } from './session.svelte.ts';

  let { session, orn: ornBalance, sol: solBalance, own, done, coins = [], swap }: {
    session: ExchangeSession; orn: string | null; sol: string | null; own: string | null;
    /** An order was made: its page, or null when several were made at once. */
    done: (ids: string[]) => void;
    /** The wallet's stablecoins, which a buy short of SOL can swap from. */
    coins?: readonly { unit: SwapCoin; balance: string | null }[];
    swap?: (coin: SwapCoin, amount?: string) => void;
  } = $props();
  const d = display();
  const { t, format, settings } = d;

  let side = $state<Side>('buy');
  // Buying opens on a market order; selling on posting a sell order.
  let kind = $state<'market' | 'limit'>('market');
  let spend = $state('');
  let priceText = $state('');
  let ornTyped = $state('');
  let picked = $state.raw<{ text: string; sol: number }>();
  /** The one offer this form trades with, opened from its card in a chat or Community.
   *  Everything else takes the best offers on the book. */
  let only = $state.raw<{ id: number; side: Side; name: string | null }>();
  let password = $state('');
  let asking = $state(false);
  let busy = $state(false);
  let issue = $state('');
  /** A newer Orien Wallet is out: the button installs it instead (1.x's "Update to Latest"). */
  let outdated = $state(false);
  let notice = $state('');
  /** What buying from the sell offers would do right now, asked of the engine. */
  let buyPlan = $state.raw<BuyPlan | null>(null);
  let planning = $state(false);
  let planIssue = $state('');
  /** Buys that failed: each asks for a new plan, so the price shown next is today's. */
  let failures = $state(0);

  const book = $derived(session.book);
  const rates = $derived(session.rates);
  const money = $derived(effective(session.money, rates));
  const code = $derived(money === 'sol' ? 'SOL' : money.toUpperCase());
  const buying = $derived(side === 'buy');
  const min = $derived(book?.minPartSol ?? '0');
  const maxOrder = $derived(book?.maxOrderSol ?? '0');
  const have = (text: string | null) => { const n = Number((text ?? '').replace(/,/g, '')); return Number.isFinite(n) && n > 0 ? n : 0; };
  const ornHeld = $derived(have(ornBalance));
  // The wallet's SOL: from its asset list, or read with the book when the list hasn't loaded.
  const solHeld = $derived(have(solBalance) || have(book?.ownSol ?? null));

  // ---- Prices ----
  const typedPrice = $derived(parseFloat(priceText.replace(/,/g, '')));
  const priceSol = $derived(picked && picked.text === priceText.trim() ? picked.sol : solFromTyped(priceText, money, rates));
  // What a price typed in money is compared as: the figure the book shows.
  const shownAs = $derived.by(() => {
    const rate = rateOf(rates, money);
    return rate && !(picked && picked.text === priceText.trim()) && typedPrice > 0 ? { typed: typedPrice, rate } : undefined;
  });
  const best = $derived(bestBuy((book?.offers ?? []).filter(o => only?.side !== 'sell' || o.id === only.id)));
  const asks = $derived(session.offersKnown ? metAsks(session.offers, () => true).filter(o => only?.side !== 'buy' || o.id === only.id) : []);
  const ask = $derived(asks[0] ?? null);
  // The offer from the card, once the book is read: it may have been taken since.
  const onlyKnown = $derived(!!only && (only.side === 'buy' ? session.offersKnown : !!book));
  const onlyGone = $derived(!!only && onlyKnown && !session.loading && !(only.side === 'buy' ? ask : best));
  // A buy at or above the cheapest sell offer takes sell offers; below it, it waits as a buy order.
  const takesAsk = $derived(buying && kind === 'limit' && !!ask && (!!only || (priceSol > 0 && crosses('buy', priceSol, Number(ask.price), shownAs))));
  /** The sell offers a limit buy takes from: every one at its price or cheaper. */
  const met = $derived(!takesAsk ? [] : only ? asks : metAsks(asks, price => crosses('buy', priceSol, price, shownAs)));
  const takes = $derived(buying && (kind === 'market' || takesAsk || !!only));
  // A sell at or below the dearest buy order sells into the buy orders at that
  // price or better, as 1.x's exMatch; above it, it is posted as a sell offer.
  const takesBid = $derived(!buying && kind === 'limit' && !!best && (!!only || (priceSol > 0 && crosses('sell', priceSol, offerPrice(best), shownAs))));
  const sells = $derived(!buying && (kind === 'market' || takesBid || !!only));
  /** Placing a sell order rather than selling into buy orders. */
  const posts = $derived(!buying && !sells);
  // The most ORN this sell can be for: either way they are locked, and the fees come on top of them. The wallet's
  // balance can be newer or older than what the network said of it.
  const ornMost = $derived(!buying && session.sellable ? Math.min(have(session.sellable.most), ornHeld || Infinity) : ornHeld);

  const ornAmount = $derived(parseFloat(ornTyped.replace(/,/g, '')));
  const ornUnits = $derived(amount(ornTyped));
  // What is spent is typed in SOL, as SOL is what pays; its worth in the chosen currency shows right under it.
  const spendSol = $derived(solFromTyped(spend, 'sol', rates));
  // More than the wallet holds is refused, not fitted to its balance: someone
  // typing dollars out of habit ("100") must not spend all their SOL.
  // The balance is shown to four decimals, so typing it as shown still goes.
  const overspent = $derived(solHeld > 0 && spendSol > solHeld + 1e-4);
  // The chosen currency; dollars when prices are shown in SOL.
  const worthMoney = $derived<Money>(money === 'sol' ? 'usd' : money);
  const worthRate = $derived(rateOf(rates, worthMoney));
  /** What an amount of SOL comes to in that currency. */
  const worth = (sol: number) => worthRate && sol > 0 ? '≈ ' + formatMoney(sol * worthRate, worthMoney, settings.language) : '';

  // Selling: buy orders filled now, dearest first, within the limit when there is one.
  const plan = $derived.by(() => {
    if (buying || !book || !ornUnits) return [];
    if (kind === 'market') return sellPlan(book.offers, ornUnits, min);
    // Into every buy order at the price or better, each at its own price; a card's order alone.
    if (!takesBid || !best) return [];
    return only ? sellPlan([best], ornUnits, min) : sellPlan(book.offers, ornUnits, min, price => crosses('sell', priceSol, price, shownAs));
  });
  const planned = $derived(fillTotals(plan));
  /** More than this wallet can sell: it holds less, or needs the rest for fees. */
  const tooMuch = $derived((ornHeld > 0 || !!session.sellable) && ornAmount > ornMost + 1e-9);
  const limitSol = $derived(totalSol(priceSol, ornAmount));
  const cost = $derived(costOf(met, ornAmount));
  // Orders better than the limit trade at their own price, so the total is theirs, not price times amount.
  const total = $derived(kind !== 'limit' ? 0 : takesAsk ? cost.sol : takesBid && plan.length ? Number(planned.sol) / 1e9 : Number(limitSol ?? 0));
  const totalWorth = $derived(worth(total));
  const summary = $derived(planSummary(buyPlan));

  // The engine says which sell offers a buy would take; ask again a moment after typing stops.
  const planKey = $derived.by(() => {
    if (!takes || !book?.signedIn) return '';
    if (kind === 'market') return spendSol > 0 ? 'sol|' + plainNumber(spendSol, 9) : '';
    // At or above a sell offer's price: what's typed, from the offers at that
    // price or cheaper, each at its own price.
    const dearest = met[met.length - 1];
    if (!ornUnits || !dearest) return '';
    // Prices come rounded to nine decimals: one more, so rounding down never leaves the dearest offer out.
    // The offers themselves are named last, so the plan is made again when they change.
    return ['orn', plain(ornUnits), plainNumber(Number(dearest.price) + 1e-9, 9), only?.id ?? '', met.map(o => o.id + ':' + o.orn).join(' ')].join('|');
  });
  $effect(() => {
    const key = planKey;
    void failures;
    buyPlan = null; planIssue = '';
    if (!key) { planning = false; return; }
    planning = true;
    let current = true;
    const timer = setTimeout(() => {
      const [by, value, limit, one] = key.split('|') as ['orn' | 'sol', string, string | undefined, string | undefined];
      session.service.planBuy(by, value, limit, one ? Number(one) : undefined).then(
        found => { if (current) { buyPlan = found; planning = false; } },
        error => { if (current) { planIssue = exchangeFailure(errorText(error), d).text; planning = false; } });
    }, 300);
    return () => { current = false; clearTimeout(timer); };
  });

  // ---- Why it cannot go yet, and what it will do ----
  const sizeNote = $derived.by(() => {
    if (!sells || !best || !ornUnits || plan.length) return '';
    const q = sellQuote(best, ornTyped, min);
    switch (q.problem) {
      case 'least': return format('Sell at least {0} ORN to this order.', shown(plain(q.least ?? 0n)));
      case 'leaves': return format('Sell up to {0} ORN, or all {1}.', shown(plain(q.most ?? 0n)), shown(best.orn));
      case 'whole': return format('This order only takes all {0} ORN at once.', shown(best.orn));
      default: return '';
    }
  });
  const status = $derived.by((): { text: string; warn: boolean; what?: string; value?: string } => {
    if (book && !book.signedIn) return { text: t('Sign in to Orien Network under Community to use the exchange.'), warn: true };
    if (book && !book.open) return { text: t('The exchange is closed right now.'), warn: true };
    if (onlyGone) return { text: t("That offer isn't open right now."), warn: true };
    if (only && !(buying ? ask : best)) return { text: t(buying ? 'Checking the sell offers…' : 'Loading…'), warn: false };
    const approx = (sol: number) => { const r = rateOf(rates, money); return r ? '≈ ' + formatMoney(sol * r, money, settings.language) : ''; };
    if (buying) {
      if (takes) {
        if (kind === 'market' && !(spendSol > 0)) return { text: t('Enter how much to spend'), warn: false };
        if (kind === 'market' && overspent) return { text: t('More than this wallet has'), warn: true };
        if (kind === 'limit' && !(ornAmount > 0)) return { text: t('Enter a price and an amount'), warn: false };
        if (planIssue) return { text: planIssue, warn: true };
        if (planning) return { text: t('Checking the sell offers…'), warn: false };
        if (!summary) return { text: t('No sell offer fits this amount'), warn: true };
        return {
          text: buyPlan?.fitted ? t('The rest of your SOL pays Solana\'s deposit and fees. Most of it comes back.')
            : buyPlan?.capped ? t(cappedReason(buyPlan.why)) : '', warn: false,
          what: format('Buys {0} ORN for {1} SOL', ornText(summary.orn, settings.language, 4), plainNumber(summary.sol, 6)),
          // A market order's worth is already under the amount typed, unless it buys for less.
          value: kind === 'market' && !buyPlan?.capped ? '' : approx(summary.sol),
        };
      }
      if (kind === 'market') return { text: t('Enter how much to spend'), warn: false };
      if (!(priceSol > 0) || !(ornAmount > 0)) return { text: t('Enter a price and an amount'), warn: false };
      const total = totalSol(priceSol, ornAmount);
      const sol = total ? unitsOf(total) : 0;
      const problem = total ? buyProblem(ornTyped, total, maxOrder, min) : null;
      if (problem === 'small') return { text: format('Minimum order is {0} SOL', shown(min)), warn: true };
      if (problem === 'big') return { text: format('One order can be at most {0} SOL.', shown(maxOrder)), warn: true };
      if (problem) return { text: t('Enter a price and an amount'), warn: false };
      return { text: '', what: t('Waits in the order book'), value: approx(sol), warn: false };
    }
    if (kind === 'limit' && !takesBid) {
      if (!(priceSol > 0) || !(ornAmount > 0)) return { text: t('Enter a price and an amount'), warn: false };
      if (ornHeld > 0 && ornAmount > ornHeld + 1e-9) return { text: t('More than this wallet has'), warn: true };
      if (tooMuch) return { text: !(ornMost > 0) ? t('More than this wallet has') : format('You can list up to {0} ORN. The rest covers fees.', ornText(Math.floor(ornMost * 1e4) / 1e4, settings.language, 4)), warn: true };
      const sol = Number(limitSol ?? 0);
      return { text: '', what: t('Posts a sell offer on the book'), value: approx(sol), warn: false };
    }
    if (!(ornAmount > 0)) {
      return { text: t('Enter an amount'), warn: false };
    }
    if (ornHeld > 0 && ornAmount > ornHeld + 1e-9) return { text: t('More than this wallet has'), warn: true };
    if (tooMuch) return { text: !(ornMost > 0) ? t('More than this wallet has') : format('You can sell up to {0} ORN. The rest covers fees.', ornText(Math.floor(ornMost * 1e4) / 1e4, settings.language, 4)), warn: true };
    if (!plan.length) {
      if (book && !best) return { text: t('There are no buy orders on the book yet. A sale fills buy orders that people have posted, so someone has to place a buy first.'), warn: true };
      if (sizeNote) return { text: sizeNote, warn: true };
      return { text: t('No buy order fits this amount'), warn: true };
    }
    const sol = Number(planned.sol) / 1e9, orn = Number(planned.orn) / 1e9;
    const part = planned.orn !== (ornUnits ?? 0n);
    return {
      text: part && !only && plan.length === mostFills ? t('One sale fills at most 5 buy orders. Sell again for the rest.') : '', warn: false,
      what: part ? format('Sells {0} ORN for {1} SOL', ornText(orn, settings.language, 4), plainNumber(sol, 4)) : format('You get {0} SOL', plainNumber(sol, 4)),
      value: approx(sol),
    };
  });
  // Refunds and payouts always go to this wallet's own Solana address, which
  // the wallet makes and uses by itself (1.x): nothing to type.
  const canPost = $derived(posts && !!book?.open && book.signedIn && !!ornUnits && !!limitSol && !tooMuch);
  const canSell = $derived(sells && !!book?.open && book.signedIn && book.fillerReady && plan.length > 0 && !tooMuch);
  const canBuy = $derived.by(() => {
    if (!buying || !book?.open || !book.signedIn) return false;
    if (takes) return !planning && !planIssue && !!summary && !(kind === 'market' && overspent);
    if (kind !== 'limit') return false;
    const total = totalSol(priceSol, ornAmount);
    return !!total && !!ornUnits && buyProblem(ornTyped, total, maxOrder, min) === null;
  });
  const ready = $derived(!busy && (buying ? canBuy : sells ? canSell : canPost));
  const label = $derived(buying ? (kind === 'market' ? t('Buy Market') : takes ? t('Buy ORN') : t('Place Buy Order')) : sells ? t('Sell ORN') : t('Post sell order'));
  const sellWait = $derived(sells && !!book && book.open && book.signedIn && !book.fillerReady);

  // ---- The form ----
  const unit = (price: number) => typedFromSol(price, money, rates);
  const placeholder = $derived.by(() => {
    const one = buying ? (ask ? Number(ask.price) : best ? offerPrice(best) : null) : best ? offerPrice(best) : ask ? Number(ask.price) : null;
    return one ? unit(one) : money === 'sol' ? '0.0001' : '0.01';
  });
  const hint = $derived.by(() => {
    if (kind !== 'limit' || !(priceSol > 0)) return '';
    if (money === 'sol') {
      const r = rates.usd;
      return r ? '≈ ' + formatMoney(priceSol * r, 'usd', settings.language) + ' ' + t('per ORN') : '';
    }
    return format('≈ {0} SOL per ORN, fixed when you place the order', bookUnit(priceSol));
  });

  // The price box says its money, and follows a change of it keeping the same price.
  let was: Money = untrack(() => money);
  $effect(() => {
    const now = money;
    if (now === was) return;
    const text = untrack(() => priceText).trim();
    const sol = untrack(() => picked && picked.text === text ? picked.sol : solFromTyped(text, was, rates));
    was = now;
    if (sol > 0) { const next = unit(sol); priceText = next; picked = { text: next, sol }; }
  });

  /** An order in the book was clicked: the form takes the other side, at its price, with all there is
   *  down to it. Without `through` it is an offer's card: that offer alone. */
  export function fill(row: Row, next: Side, through?: Reach) {
    side = next; kind = 'limit'; issue = ''; notice = '';
    only = through ? undefined : { id: row.id, side: next, name: row.name };
    const { price, orn } = through ?? row, text = unit(price);
    priceText = text; picked = { text, sol: price };
    ornTyped = plainNumber(orn, 9);
    if (through?.short) notice = t(next === 'buy' ? 'One buy takes at most 5 offers. Buy again for the rest.' : 'One sale fills at most 5 buy orders. Sell again for the rest.');
  }
  /** The Buy side, as after a swap into SOL. */
  export function buy() { choose('buy'); }
  function choose(next: Side) { if (side === next) return; side = next; only = undefined; kind = next === 'buy' ? 'market' : 'limit'; issue = ''; notice = ''; }
  function setKind(next: 'market' | 'limit') { kind = next; only = undefined; issue = ''; notice = ''; }

  // What the wallet's SOL can spend on ORN once Solana's deposit and fees are set aside.
  const takeExtra = $derived(Number(book?.takeExtraSol ?? 0) || 0);
  const orderExtra = $derived(Number(book?.orderExtraSol ?? 0) || 0);
  const solFree = (extra: number) => Math.max(0, solHeld - extra);
  const limit = $derived(buying ? Math.min(solFree(takes ? takeExtra : orderExtra) || Infinity, unitsOf(maxOrder) || Infinity) : ornMost);
  const base = $derived(Number.isFinite(limit) ? limit : 0);
  const open = $derived(!buying ? ornMost > 0 : kind === 'limit' ? base > 0 && priceSol > 0 : solHeld > 0);
  function apply(share: number) {
    if (buying && kind === 'market') {
      spend = share ? plainNumber(Math.floor(solFree(takeExtra) * share / 100 * 1e4) / 1e4, 4) : '';
    } else if (buying) {
      ornTyped = share ? plainNumber(Math.floor(base * share / 100 / priceSol * 1e4) / 1e4, 4) : '';
    } else ornTyped = share ? plainNumber(Math.floor(ornMost * share / 100 * 1e4) / 1e4, 4) : '';
  }
  // The share of what is held that the amount in the form comes to, when it is one of the buttons.
  const percent = $derived.by(() => {
    if (!open) return null;
    if (buying && kind === 'market') return shareOf(spendSol, solFree(takeExtra), 1e-4);
    return shareOf(ornAmount, buying ? base / priceSol : ornMost, 1e-4);
  });
  // A buy short of SOL, or a wallet with next to none, and a stablecoin in the
  // wallet: one line offers to swap it to SOL, filled in with what is still
  // needed (plus 1% for the rate moving), never more than there is.
  const solWanted = $derived.by(() => {
    if (!buying) return 0;
    if (kind === 'market') return spendSol > 0 ? spendSol : 0;
    return total;
  });
  // Each offer taken needs its own deposit and fees.
  const shortSol = $derived(solWanted > 0 ? solWanted + (takes ? takeExtra * Math.max(1, cost.parts) : orderExtra) - solHeld : 0);
  const swapOffer = $derived.by(() => {
    if (!buying || !swap || !(shortSol > 1e-9 || solHeld < Math.max(takeExtra, orderExtra, 0.001))) return undefined;
    const coin = coins.map(c => ({ ...c, held: have(c.balance) })).filter(c => c.held > 0).sort((a, b) => b.held - a.held)[0];
    if (!coin) return undefined;
    const usd = rateOf(rates, 'usd');
    const amount = shortSol > 1e-9 && usd ? Math.min(Math.ceil(shortSol * usd * 1.01 * 100 - 1e-6) / 100, coin.held) : 0;
    return { unit: coin.unit, balance: coin.balance!, amount: amount > 0 ? plainNumber(amount, 6) : undefined };
  });
  // "{0} in this wallet" with the amount in bold, in any word order.
  const inWallet = $derived(format('{0} in this wallet', '\u0000').split('\u0000'));
  const heldNote = $derived(buying
    ? (solHeld > 0 ? format('of your {0} SOL', plainNumber(solHeld, 4)) : format('Most {0} SOL', shown(maxOrder)))
    : ornBalance ? format('of your {0} ORN', ornText(ornHeld, settings.language, 4)) : '');
  const heldWorth = $derived(buying ? worth(solHeld > 0 ? solHeld : unitsOf(maxOrder)) : '');

  async function submit() {
    if (!ready || !book) return;
    busy = true; issue = ''; notice = '';
    try {
      if (buying && takes) {
        const parts = buyPlan!.parts;
        // What a failed part would have cost is spent on the next offers
        // (1.x), never at a higher price than the dearest one planned.
        const [by] = planKey.split('|') as ['orn' | 'sol', string, string | undefined];
        const ceiling = ceilingOf(parts);
        const again = async (skip: ReadonlySet<number>, missedSol: number) => {
          if (!(missedSol > 0) || !(ceiling > 0)) return [];
          const next = await session.service.planBuy('sol', plainNumber(missedSol, 9), plainNumber(ceiling * (1 + 1e-9), 9));
          return next.parts.filter(p => !skip.has(p.offer));
        };
        const { taken, error } = await takeParts(session.service, parts, own ?? '', asking ? password : null, by === 'sol' ? again : undefined);
        if (taken.length) {
          ornTyped = ''; spend = ''; password = '';
          session.paying = taken[0]!.id;
          await session.untilKnown(taken[0]!.id);
          if (error) { const f = exchangeFailure(errorText(error), d); if (f.ask) asking = true; }
          if (error) issue = format('Took {0} of {1} offers so far. {2}', taken.length, parts.length, exchangeFailure(errorText(error), d).text);
          else if (taken.length > 1) notice = taken.every(x => x.paidFromWallet) ? t("Several offers were taken. Your wallet pays each one from its Solana balance once the seller's ORN are locked for you.") : t("Several offers were taken. Add SOL to this wallet's Solana address and it pays the rest by itself.");
          void session.refresh();
          if (!error) done(taken.map(x => x.id));
        } else throw error;
      } else if (buying) {
        const total = totalSol(priceSol, ornAmount)!;
        const made = await session.placing.buy(plain(ornUnits!), plain(toUnits(total)!), own ?? '', asking ? password : null);
        password = ''; ornTyped = '';
        session.paying = made.id;
        await session.untilKnown(made.id);
        done([made.id]);
      } else if (!sells) {
        await session.service.postOffer(plain(ornUnits!), plain(toUnits(limitSol!)!), own ?? '', asking ? password : null);
        password = ''; ornTyped = ''; asking = false;
        notice = t('Sell offer posted. It waits on the book until someone buys it.');
        await session.refresh();
        done([]);
      } else {
        const ids: string[] = [];
        try {
          // On past a buy order that fails (taken by someone else first), as 1.x.
          let last: unknown;
          const batch = newBatch();
          for (const f of plan) {
            try { ids.push((await session.service.sell(f.offer.id, plain(f.orn), own ?? '', asking ? password : null, batch)).id); }
            catch (error) { last = error; if (exchangeFailure(errorText(error), d).ask || exchangeFailure(errorText(error), d).update) throw error; }
          }
          if (last !== undefined) {
            if (!ids.length) throw last;
            issue = format('Sold {0} of {1} so far. {2}', ids.length, plan.length, exchangeFailure(errorText(last), d).text);
          }
        } catch (error) {
          if (!ids.length) throw error;
          issue = format('Sold {0} of {1} so far. {2}', ids.length, plan.length, exchangeFailure(errorText(error), d).text);
        }
        password = ''; ornTyped = '';
        void session.refresh();
        if (!issue) done(ids);
      }
    } catch (error) {
      const failure = exchangeFailure(errorText(error), d);
      if (failure.ask) asking = true;
      if (failure.update) outdated = true;
      issue = failure.text;
      // Asked for a password, the same order goes on; else the book may have changed under it.
      if (buying && takes && !failure.ask) { failures++; void session.refresh(); }
    } finally { busy = false; }
  }
  async function update() {
    busy = true; notice = '';
    try { await session.service.update(); }
    catch (error) {
      issue = errorText(error).startsWith('A payment or swap') ? t('A payment or swap is still going. Try again in a minute.') : t('Update failed, try again');
    }
    finally { busy = false; }
  }
</script>

<form onsubmit={event => { event.preventDefault(); void submit(); }}>
  <div class="sides" role="group" aria-label={t('Buy / Sell')}>
    <button type="button" aria-pressed={buying} onclick={() => choose('buy')}>{t('Buy ORN')}</button>
    <button type="button" aria-pressed={!buying} onclick={() => choose('sell')}>{t('Sell ORN')}</button>
  </div>
  <div class="body">
    <div class="kinds" role="group">
      <button class="ui-chip" type="button" aria-pressed={kind === 'market'} onclick={() => setKind('market')}>{t('Market order')}</button>
      <button class="ui-chip" type="button" aria-pressed={kind === 'limit'} onclick={() => setKind('limit')}>{t('Limit order')}</button>
    </div>

    {#if only}
      <div class="field only"><span dir="auto">{only.name ? format(buying ? 'Offer from {0}' : 'Order from {0}', only.name) : t(buying ? 'Sell offer' : 'Buy order')}</span>
        <button type="button" onclick={() => only = undefined}>{t('Any offer')}</button></div>
    {/if}
    {#if buying && kind === 'market'}
      <label class="field"><span>{format('Spend ({0})', 'SOL')}</span>
        <input bind:value={spend} inputmode="decimal" autocomplete="off" placeholder="0"/></label>
      <p class="hint under"><span>{heldNote}{heldWorth ? ' ' + heldWorth : ''}</span></p>
      {#if worthRate}
        <div class="field total"><span>{format('Total ({0})', worthMoney.toUpperCase())}</span><output><span>{worth(spendSol) || formatMoney(0, worthMoney, settings.language)}</span></output></div>
      {/if}
    {/if}
    {#if kind === 'limit'}
      <label class="field"><span>{format('Price per ORN ({0})', code)}</span>
        <input bind:value={priceText} readonly={!!only} inputmode="decimal" autocomplete="off" placeholder={placeholder}/></label>
      {#if hint}<p class="hint">{hint}</p>{/if}
    {/if}
    {#if !(buying && kind === 'market')}
      <label class="field"><span>{t('Amount (ORN)')}</span>
        <input bind:value={ornTyped} inputmode="decimal" autocomplete="off" placeholder="0"/></label>
    {/if}
    {#if kind === 'limit'}
      <div class="field total"><span>{t('Total (SOL)')}</span><output><span>{total ? plainNumber(total, 6) : '0'}</span>{#if totalWorth}<span class="worth">{totalWorth}</span>{/if}</output></div>
    {/if}

    <div class="share" class:off={!open} class:sell={!buying}>
      <div class="steps" role="group" aria-label={t('Max')}>
        <span class="line" aria-hidden="true"><span style:width={(percent ?? 0) + '%'}></span></span>
        {#each [0, 25, 50, 75, 100] as step}
          <button type="button" disabled={!open} class:on={step <= (percent ?? 0)} aria-pressed={percent === step} aria-label={step + '%'}
            onclick={() => apply(step)}><i></i><span>{step + '%'}</span></button>
        {/each}
      </div>
      {#if heldNote && !(buying && kind === 'market')}<span class="of">{heldNote}{heldWorth ? ' ' + heldWorth : ''}</span>{/if}
    </div>

    <div class="status" class:warn={status.warn}>
      <span>{status.what || status.text}</span>{#if status.value && status.value !== totalWorth}<span class="val">{status.value}</span>{/if}
    </div>
    {#if status.what && status.text}<p class="note" class:warn={status.warn}>{status.text}</p>{/if}
    {#if swapOffer && swap}
      {@const offer = swapOffer}
      <div class="swap-hint">
        <Mark unit={offer.unit === 'USDT' ? 'usdt' : 'USDC'} size={18}/>
        <span>{inWallet[0]}<b>{formatAmount(offer.balance, false)} {offer.unit}</b>{inWallet[1]}</span>
        <button type="button" onclick={() => swap(offer.unit, offer.amount)}>{t('Swap to SOL →')}</button>
      </div>
    {/if}
    {#if sellWait}<p class="note" role="status">{t('Selling is getting ready. Try again in a moment.')}</p>{/if}
    {#if asking}
      <label class="field"><span>{t('Wallet password')}</span>
        <input type="password" bind:value={password} autocomplete="current-password" disabled={busy}/></label>
    {/if}
    {#if issue}<p class="note warn" role="alert">{issue}</p>{/if}
    {#if notice}<p class="note" role="status">{notice}</p>
    {:else if posts}<p class="note" role="status">{t(busy ? 'Locking your ORN…' : LOCKS)}</p>{/if}
    {#if outdated}
      <button class="go" class:buy={buying} class:sell={!buying} type="button" disabled={busy} onclick={update}>{#if busy}<span class="spinner"></span>{:else}{t('Update to Latest')}{/if}</button>
    {:else}
      <button class="go" class:buy={buying} class:sell={!buying} type="submit" disabled={!ready}>{#if busy}<span class="spinner"></span>{:else}{label}{/if}</button>
    {/if}
  </div>
</form>

<style>
  form { container-type: inline-size; display: flex; flex-direction: column; font-size: 13px; font-variant-numeric: tabular-nums; }
  .sides, .kinds { display: flex; align-items: center; color: var(--dim); }
  .sides { gap: 25px; padding: 0 var(--gx); border-bottom: 1px solid var(--stroke); }
  .sides button, .kinds button { position: relative; font-weight: 490; }
  .sides button { min-height: 45px; }
  .sides button:hover, .sides button[aria-pressed=true], .kinds button:hover, .kinds button[aria-pressed=true] { color: var(--ink); }
  .sides button[aria-pressed=true]::after { content: ''; position: absolute; inset: auto 0 -1px; height: 2px; background: var(--accent); }
  .body { display: flex; flex-direction: column; padding: 0 var(--gx) var(--gx); }
  /* In a slim column its edge is that of the recent trades under it. */
  @container (max-width: 300px) { .sides, .body { --gx: 18px; } }
  .kinds { flex-wrap: wrap; gap: 6px; padding-block: 8px; }
  .kinds button[aria-pressed=true] { font-weight: 560; }
  .field { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 42px; border-top: 1px solid var(--divider); color: var(--dim); }
  .field > span { padding-block: 8px; }
  .field input { flex: 1; min-width: 0; text-align: right; outline: none; color: var(--ink); font-size: 14px; font-weight: 500; }
  .field input::placeholder { color: var(--quiet); opacity: .6; }
  .field.only { color: var(--ink); font-weight: 520; }
  .field.only span { min-width: 0; overflow-wrap: anywhere; }
  .field.only button { flex: none; color: var(--accent); font-weight: 560; }
  .field.only button:hover { opacity: .72; }
  /* The worth sits beside the total, and under it only when both don't fit. */
  .field.total > span { flex: none; max-width: 60%; }
  .field.total output { display: flex; flex-wrap: wrap; justify-content: flex-end; align-items: baseline; gap: 2px 7px; min-width: 0; padding-block: 8px; font-weight: 520; color: var(--ink); }
  .field.total output span { white-space: nowrap; }
  .field.total .worth { font-size: 11.5px; font-weight: 400; color: var(--dim); }
  .hint { margin: 0; padding: 0 0 8px; font-size: 11.5px; color: var(--dim); text-align: right; }
  .under { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 0 12px; margin-top: -4px; }
  .share { display: flex; flex-direction: column; align-items: stretch; gap: 6px; padding: 8px 0; min-height: 40px; border-top: 1px solid var(--divider); font-size: 12px; color: var(--dim); }
  .share.off { opacity: .45; }
  /* As 1.x: five circles on a line, filled up to the share chosen. */
  .steps { position: relative; display: flex; justify-content: space-between; margin: 4px 0 2px; }
  .steps .line { position: absolute; left: 17px; right: 17px; top: 6px; height: 3px; border-radius: 2px; background: var(--stroke); }
  .steps .line span { display: block; height: 100%; border-radius: inherit; background: var(--good); transition: width .15s ease; }
  .steps button { position: relative; display: flex; flex-direction: column; align-items: center; gap: 7px; width: 34px; padding: 0;
    font-size: 11px; font-variant-numeric: tabular-nums; color: var(--quiet); white-space: nowrap; }
  .steps button i { width: 15px; height: 15px; border-radius: 50%; border: 2px solid var(--stroke); background: var(--background); transition: border-color .15s, background .15s; }
  .steps button:enabled:hover, .steps button.on { color: var(--ink); }
  .steps button:enabled:hover i { border-color: var(--good); }
  .steps button.on i { border-color: var(--good); background: var(--good); }
  .share.sell .steps .line span, .share.sell .steps button.on i { background: var(--danger, #e5675d); }
  .share.sell .steps button.on i, .share.sell .steps button:enabled:hover i { border-color: var(--danger, #e5675d); }
  .steps button:disabled { cursor: default; opacity: 1; }
  .share .of { text-align: center; font-size: 11.5px; color: var(--quiet); font-variant-numeric: tabular-nums; min-width: 0; overflow-wrap: anywhere; }
  /* One line sits in 42px; more lines keep the same space from the line above. */
  .status { display: flex; align-items: center; justify-content: space-between; gap: 10px; min-height: 42px; padding-block: 11px; border-top: 1px solid var(--divider); font-size: 12.5px; font-weight: 500; }
  .status.warn { color: var(--danger, #e5675d); }
  .status .val { color: var(--dim); font-weight: 440; }
  .note { margin: 0 0 8px; font-size: 12px; line-height: 1.5; color: var(--dim); }
  /* From edge to edge of the ticket, as its other lines; the text keeps the padding. */
  .swap-hint { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 9px; min-height: 42px; margin: 0 calc(var(--gx) * -1) 10px;
    padding: 9px var(--gx); border-block: 1px solid var(--stroke); font-size: 12.5px; color: var(--dim); }
  .swap-hint b { font-weight: 560; color: var(--ink); }
  .swap-hint button { margin-inline-start: auto; color: var(--accent); font-weight: 600; white-space: nowrap; transition: opacity .15s; }
  .swap-hint button:hover { opacity: .72; }
  .note.warn { color: var(--quiet); }
  .go { min-height: 38px; margin-top: 4px; border-radius: 6px; font-weight: 540; font-size: 13px; color: var(--background); background: var(--ink); display: inline-flex; align-items: center; justify-content: center; }
  .go:enabled:hover { background: var(--quiet); }
  .go.buy:enabled { background: color-mix(in srgb, var(--good, #5fd3a1) 82%, var(--dim)); color: #0c2216; }
  .go.buy:enabled:hover { background: color-mix(in srgb, var(--good, #5fd3a1) 90%, var(--dim)); }
  .go.sell:enabled { background: color-mix(in srgb, var(--danger, #e5675d) 65%, var(--dim)); color: #2b0d0d; }
  .go.sell:enabled:hover { background: color-mix(in srgb, var(--danger, #e5675d) 75%, var(--dim)); }
  .go:disabled { background: var(--selected); color: var(--dim); opacity: 1; }
  .spinner { width: 14px; height: 14px; border: 2px solid currentColor; border-right-color: transparent; border-radius: 50%; animation: spin .7s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
