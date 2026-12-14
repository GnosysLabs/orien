<script lang="ts">
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { amount, buyProblem, errorText, shown, sellQuote, validAddress } from '../../services/exchange.ts';
  import {
    bestBuy, bookUnit, crosses, effective, fillTotals, money as formatMoney, offerPrice, ornText, plainNumber, rateOf,
    sellPlan, shareOf, solFromTyped, totalSol, typedFromSol, unitsOf, type Money, type Row, type Side,
  } from '../../services/market.ts';
  import { plain, toUnits } from '../../services/staking.ts';
  import { exchangeFailure, sample } from './copy.ts';
  import type { ExchangeSession } from './session.svelte.ts';

  let { session, orn: ornBalance, sol: solBalance, own, done }: {
    session: ExchangeSession; orn: string | null; sol: string | null; own: string | null;
    /** An order was made: its page, or null when several were made at once. */
    done: (ids: string[]) => void;
  } = $props();
  const { t, format, settings } = display();

  let side = $state<Side>('buy');
  let kind = $state<'market' | 'limit'>('limit');
  let spend = $state('');
  let priceText = $state('');
  let ornTyped = $state('');
  let picked = $state.raw<{ text: string; sol: number }>();
  let address = $state(untrack(() => own) ?? '');
  let password = $state('');
  let asking = $state(false);
  let busy = $state(false);
  let issue = $state('');

  const book = $derived(session.book);
  const rates = $derived(session.rates);
  const money = $derived(effective(session.money, rates));
  const code = $derived(money === 'sol' ? 'SOL' : money.toUpperCase());
  const buying = $derived(side === 'buy');
  const min = $derived(book?.minPartSol ?? '0');
  const maxOrder = $derived(book?.maxOrderSol ?? '0');
  const have = (text: string | null) => { const n = Number((text ?? '').replace(/,/g, '')); return Number.isFinite(n) && n > 0 ? n : 0; };
  const ornHeld = $derived(have(ornBalance));
  const solHeld = $derived(have(solBalance));

  // ---- Prices ----
  const typedPrice = $derived(parseFloat(priceText.replace(/,/g, '')));
  const priceSol = $derived(picked && picked.text === priceText.trim() ? picked.sol : solFromTyped(priceText, money, rates));
  // What a price typed in money is compared as: the figure the book shows.
  const shownAs = $derived.by(() => {
    const rate = rateOf(rates, money);
    return rate && !(picked && picked.text === priceText.trim()) && typedPrice > 0 ? { typed: typedPrice, rate } : undefined;
  });
  const meets = (price: number) => crosses('sell', priceSol, price, shownAs);
  const best = $derived(bestBuy(book?.offers ?? []));
  const cheapestSale = $derived(session.sales.length ? Math.min(...session.sales.map(s => s.price)) : null);

  const ornAmount = $derived(parseFloat(ornTyped.replace(/,/g, '')));
  const ornUnits = $derived(amount(ornTyped));
  const spendSol = $derived(spend.trim() ? solFromTyped(spend, money, rates) : NaN);

  // Selling: buy orders filled now, dearest first, within the limit when there is one.
  const plan = $derived.by(() => {
    if (buying || !book || !ornUnits) return [];
    return sellPlan(book.offers, ornUnits, min, kind === 'limit' ? meets : undefined);
  });
  const planned = $derived(fillTotals(plan));
  const limitSol = $derived(buying ? totalSol(priceSol, ornAmount) : plan.length ? plain(planned.sol) : totalSol(priceSol, ornAmount));

  // ---- Why it cannot go yet, and what it will do ----
  const sizeNote = $derived.by(() => {
    if (buying || !best || !ornUnits || plan.length) return '';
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
    const approx = (sol: number) => { const r = rateOf(rates, money); return r ? '≈ ' + formatMoney(sol * r, money, settings.language) : ''; };
    if (buying) {
      if (kind === 'market') {
        if (!(spendSol > 0)) return { text: t('Enter how much to spend'), warn: false };
        return { text: t('Nobody can sell to you straight from the book here. Use Limit to place a buy order that sellers fill.'), warn: true };
      }
      if (!(priceSol > 0) || !(ornAmount > 0)) return { text: t('Enter a price and an amount'), warn: false };
      const total = totalSol(priceSol, ornAmount);
      const sol = total ? unitsOf(total) : 0;
      const problem = total ? buyProblem(ornTyped, total, maxOrder, min) : null;
      if (problem === 'small') return { text: format('Minimum order is {0} SOL', shown(min)), warn: true };
      if (problem === 'big') return { text: format('One order can be at most {0} SOL.', shown(maxOrder)), warn: true };
      if (problem) return { text: t('Enter a price and an amount'), warn: false };
      const aside = cheapestSale !== null && priceSol >= cheapestSale * (1 - 1e-9)
        ? t('Sell offers listed here cannot be taken from this wallet yet. Your order waits for a seller.') : '';
      return { text: aside, what: t('Waits in the order book'), value: approx(sol), warn: false };
    }
    if (kind === 'limit' && !(priceSol > 0) || !(ornAmount > 0)) {
      return { text: kind === 'limit' ? t('Enter a price and an amount') : t('Enter an amount'), warn: false };
    }
    if (ornHeld > 0 && ornAmount > ornHeld + 1e-9) return { text: t('More than this wallet has'), warn: true };
    if (!plan.length) {
      if (book && !best) return { text: t('There are no buy orders on the book yet. A sale fills buy orders that people have posted, so someone has to place a buy first.'), warn: true };
      if (sizeNote) return { text: sizeNote, warn: true };
      return { text: kind === 'limit' && best ? t('No buy order meets this price yet. A sale only fills buy orders already on the book.') : t('No buy order fits this amount'), warn: true };
    }
    const sol = Number(planned.sol) / 1e9, orn = Number(planned.orn) / 1e9;
    const part = planned.orn !== (ornUnits ?? 0n);
    return {
      text: '', warn: false,
      what: part ? format('Sells {0} ORN for {1} SOL', ornText(orn, settings.language, 4), plainNumber(sol, 4)) : format('You get {0} SOL', plainNumber(sol, 4)),
      value: approx(sol),
    };
  });
  const addressOk = $derived(!!own || validAddress(address, sample()));
  const canSell = $derived(!buying && !!book?.open && book.signedIn && book.fillerReady && plan.length > 0 && ornHeld >= 0
    && !(ornHeld > 0 && ornAmount > ornHeld + 1e-9));
  const canBuy = $derived.by(() => {
    if (!buying || kind !== 'limit' || !book?.open || !book.signedIn || !addressOk) return false;
    const total = totalSol(priceSol, ornAmount);
    return !!total && !!ornUnits && buyProblem(ornTyped, total, maxOrder, min) === null;
  });
  const ready = $derived(!busy && (buying ? canBuy : canSell));
  const label = $derived(buying ? (kind === 'limit' ? t('Place Buy Order') : t('Buy ORN')) : t('Sell ORN'));
  const sellWait = $derived(!buying && !!book && book.open && book.signedIn && !book.fillerReady);

  // ---- The form ----
  const unit = (price: number) => typedFromSol(price, money, rates);
  const placeholder = $derived.by(() => {
    const one = buying ? (cheapestSale ?? (bestBuy(book?.offers ?? []) ? offerPrice(bestBuy(book?.offers ?? [])!) : null)) : best ? offerPrice(best) : cheapestSale;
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

  /** An order in the book was clicked: the form takes the other side, its price and all of it. */
  export function fill(row: Row, next: Side) {
    side = next; kind = 'limit'; issue = '';
    const text = unit(row.price);
    priceText = text; picked = { text, sol: row.price };
    ornTyped = plainNumber(row.orn, 9);
  }
  function choose(next: Side) { if (side === next) return; side = next; kind = next === 'buy' ? 'limit' : 'market'; issue = ''; }
  function setKind(next: 'market' | 'limit') { kind = next; issue = ''; }

  const limit = $derived(buying ? Math.min(solHeld || Infinity, unitsOf(maxOrder) || Infinity) : ornHeld);
  const base = $derived(Number.isFinite(limit) ? limit : 0);
  const open = $derived(!buying ? ornHeld > 0 : kind === 'limit' ? base > 0 && priceSol > 0 : solHeld > 0);
  function apply(share: number) {
    if (buying && kind === 'market') {
      const sol = solHeld * share / 100, rate = rateOf(rates, money);
      spend = share ? String(money === 'sol' ? Math.floor(sol * 1e4) / 1e4 : Math.floor(sol * (rate ?? 0) * 100) / 100) : '';
    } else if (buying) {
      ornTyped = share ? plainNumber(Math.floor(base * share / 100 / priceSol * 1e4) / 1e4, 4) : '';
    } else ornTyped = share ? plainNumber(Math.floor(ornHeld * share / 100 * 1e4) / 1e4, 4) : '';
  }
  // The share of what is held that the amount in the form comes to, when it is one of the buttons.
  const percent = $derived.by(() => {
    if (!open) return null;
    if (buying && kind === 'market') {
      const rate = rateOf(rates, money);
      return shareOf(parseFloat(spend.replace(/,/g, '')), money === 'sol' ? solHeld : solHeld * (rate ?? 0), money === 'sol' ? 1e-4 : 0.01);
    }
    return shareOf(ornAmount, buying ? base / priceSol : ornHeld, 1e-4);
  });
  const heldNote = $derived(buying
    ? (solHeld > 0 ? format('of your {0} SOL', plainNumber(solHeld, 4)) : format('Most {0} SOL', shown(maxOrder)))
    : ornBalance ? format('of your {0} ORN', ornText(ornHeld, settings.language, 4)) : '');

  async function submit() {
    if (!ready || !book) return;
    busy = true; issue = '';
    try {
      if (buying) {
        const total = totalSol(priceSol, ornAmount)!;
        const made = await session.service.buy(plain(ornUnits!), plain(toUnits(total)!), (own ?? address).trim(), asking ? password : null);
        password = ''; ornTyped = '';
        session.paying = made.id;
        await session.untilKnown(made.id);
        done([made.id]);
      } else {
        const ids: string[] = [];
        try {
          for (const f of plan) {
            ids.push((await session.service.sell(f.offer.id, plain(f.orn), (own ?? address).trim(), asking ? password : null)).id);
          }
        } catch (error) {
          if (!ids.length) throw error;
          issue = format('Sold {0} of {1} so far. {2}', ids.length, plan.length, exchangeFailure(errorText(error), t).text);
        }
        password = ''; ornTyped = '';
        void session.refresh();
        if (!issue) done(ids);
      }
    } catch (error) {
      const failure = exchangeFailure(errorText(error), t);
      if (failure.ask) asking = true;
      issue = failure.text;
    } finally { busy = false; }
  }
</script>

<form onsubmit={event => { event.preventDefault(); void submit(); }}>
  <div class="sides" role="group" aria-label={t('Buy / Sell')}>
    <button type="button" aria-pressed={buying} onclick={() => choose('buy')}>{t('Buy ORN')}</button>
    <button type="button" aria-pressed={!buying} onclick={() => choose('sell')}>{t('Sell ORN')}</button>
  </div>
  <div class="body">
    <div class="kinds" role="group">
      <button type="button" aria-pressed={kind === 'market'} onclick={() => setKind('market')}>{t('Market order')}</button>
      <button type="button" aria-pressed={kind === 'limit'} onclick={() => setKind('limit')}>{t('Limit order')}</button>
    </div>

    {#if buying && kind === 'market'}
      <label class="field"><span>{format('Spend ({0})', code)}</span>
        <input bind:value={spend} inputmode="decimal" autocomplete="off" placeholder="0"/></label>
    {/if}
    {#if kind === 'limit'}
      <label class="field"><span>{format('Price per ORN ({0})', code)}</span>
        <input bind:value={priceText} inputmode="decimal" autocomplete="off" placeholder={placeholder}/></label>
      {#if hint}<p class="hint">{hint}</p>{/if}
    {/if}
    {#if !(buying && kind === 'market')}
      <label class="field"><span>{t('Amount (ORN)')}</span>
        <input bind:value={ornTyped} inputmode="decimal" autocomplete="off" placeholder="0"/></label>
    {/if}
    {#if kind === 'limit'}
      <div class="field total"><span>{t('Total (SOL)')}</span><output>{limitSol ? plainNumber(Number(limitSol), 6) : '0'}</output></div>
    {/if}

    <div class="share" class:off={!open}>
      <span>{heldNote}</span>
      <div class="steps" role="group" aria-label={t('Max')}>
        {#each [25, 50, 75, 100] as step}
          <button type="button" disabled={!open} aria-pressed={percent === step} aria-label={step + '%'}
            onclick={() => apply(step)}>{step === 100 ? t('Max') : step + '%'}</button>
        {/each}
      </div>
    </div>

    <div class="status" class:warn={status.warn}>
      <span>{status.what || status.text}</span>{#if status.value}<span class="val">{status.value}</span>{/if}
    </div>
    {#if status.what && status.text}<p class="note" class:warn={status.warn}>{status.text}</p>{/if}
    {#if sellWait}<p class="note" role="status">{t('Selling is getting ready. Try again in a moment.')}</p>{/if}
    {#if !own}
      <label class="field stack"><span>{buying ? t('Your SOL wallet (for refunds & leftovers)') : t('Where your SOL should go, such as your Phantom wallet')}</span>
        <input bind:value={address} oninput={() => issue = ''} autocomplete="off" spellcheck="false" placeholder={t('Your Solana address')}/></label>
      {#if address.trim() && !addressOk}<p class="note warn">{t('That is not a Solana address.')}</p>{/if}
    {/if}
    {#if asking}
      <label class="field"><span>{t('Wallet password')}</span>
        <input type="password" bind:value={password} autocomplete="current-password" disabled={busy}/></label>
    {/if}
    {#if issue}<p class="note warn" role="alert">{issue}</p>{/if}
    <button class="go" type="submit" disabled={!ready}>{#if busy}<span class="spinner"></span>{:else}{label}{/if}</button>
  </div>
</form>

<style>
  form { display: flex; flex-direction: column; font-size: 13px; font-variant-numeric: tabular-nums; }
  .sides, .kinds { display: flex; align-items: center; color: var(--dim); }
  .sides { gap: 25px; padding: 0 var(--gx); border-bottom: 1px solid var(--stroke); }
  .sides button, .kinds button { position: relative; font-weight: 490; }
  .sides button { min-height: 45px; }
  .sides button:hover, .sides button[aria-pressed=true], .kinds button:hover, .kinds button[aria-pressed=true] { color: var(--ink); }
  .sides button[aria-pressed=true]::after { content: ''; position: absolute; inset: auto 0 -1px; height: 2px; background: var(--accent); }
  .body { display: flex; flex-direction: column; padding: 0 var(--gx) var(--gx); }
  .kinds { gap: 18px; min-height: 40px; font-size: 12.5px; }
  .kinds button[aria-pressed=true] { font-weight: 560; }
  .field { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 42px; border-top: 1px solid var(--divider); color: var(--dim); }
  .field input { flex: 1; min-width: 0; text-align: right; outline: none; color: var(--ink); font-size: 14px; font-weight: 500; }
  .field input::placeholder { color: var(--quiet); opacity: .6; }
  .field.stack { flex-direction: column; align-items: stretch; justify-content: center; gap: 4px; padding: 9px 0; }
  .field.stack input { text-align: left; font-size: 12.5px; }
  .field.total output { font-weight: 520; color: var(--ink); }
  .hint { margin: 0; padding: 0 0 8px; font-size: 11.5px; color: var(--dim); text-align: right; }
  .share { display: flex; flex-direction: column; align-items: stretch; gap: 6px; padding: 8px 0; min-height: 40px; border-top: 1px solid var(--divider); font-size: 12px; color: var(--dim); }
  .share.off { opacity: .45; }
  .steps { display: flex; justify-content: space-between; gap: 12px; flex: none; }
  .steps button { white-space: nowrap; }
  .share > span { min-width: 0; overflow-wrap: anywhere; }
  .steps button { font-size: 12px; font-weight: 490; color: var(--quiet); }
  .steps button:enabled:hover, .steps button[aria-pressed=true] { color: var(--ink); }
  .steps button:disabled { cursor: default; opacity: 1; }
  .status { display: flex; align-items: center; justify-content: space-between; gap: 10px; min-height: 42px; border-top: 1px solid var(--divider); font-size: 12.5px; font-weight: 500; }
  .status.warn { color: var(--danger, #e5675d); }
  .status .val { color: var(--dim); font-weight: 440; }
  .note { margin: 0 0 8px; font-size: 12px; line-height: 1.5; color: var(--dim); }
  .note.warn { color: var(--quiet); }
  .go { min-height: 38px; margin-top: 4px; border-radius: 6px; font-weight: 540; font-size: 13px; color: var(--background); background: var(--ink); display: inline-flex; align-items: center; justify-content: center; }
  .go:enabled:hover { background: var(--quiet); }
  .go:disabled { background: var(--selected); color: var(--dim); opacity: 1; }
  .spinner { width: 14px; height: 14px; border: 2px solid currentColor; border-right-color: transparent; border-radius: 50%; animation: spin .7s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
