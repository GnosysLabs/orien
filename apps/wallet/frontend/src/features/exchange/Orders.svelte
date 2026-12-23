<script lang="ts">
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import { tick } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { errorText, isFinished, type Order } from '../../services/exchange.ts';
  import { bookUnit, effective, ornText, priceIn } from '../../services/market.ts';
  import { exchangeFailure, offerTitle, orderTitle, saleLine, saleNote, stageLine } from './copy.ts';
  import { engineText } from './engine.ts';
  import { clock, freeAt, heldStatus, isHeld, isSelling } from './held.ts';
  import Going from './Going.svelte';
  import Held from './Held.svelte';
  import { offerListing } from './listing.ts';
  import { cancelButton, cancelStatus, idle, stopAsking, tapCancel } from './cancelling.ts';
  import { openLines, orderLine, reveal, rowKey, solText, type OrderLine } from './openOrders.ts';
  import type { ExchangeSession } from './session.svelte.ts';
  import ShareOffer from './ShareOffer.svelte';

  export type Tab = 'open' | 'history' | 'trades' | 'balances';
  // The panel under the chart: what is under way, what finished, the swaps that
  // completed, and what this wallet holds, as flat rows.
  let { session, tab = $bindable(), open, orn, sol }: { session: ExchangeSession; tab: Tab; open: (id: string) => void; orn: string | null; sol: string | null } = $props();
  const d = display();
  const { t, settings } = d;
  let problem = $state('');
  let busy = $state(false);

  const buys = $derived(session.book?.offers ?? []);
  const lines = $derived(openLines(session.orders, session.myOffers, session.offers, buys));
  const finished = $derived(session.orders.filter(isFinished).sort((a, b) => b.created - a.created));
  const completed = $derived(finished.filter(o => o.stage === 'done'));
  const tabs = $derived([
    { id: 'open' as Tab, label: t('Open orders'), count: lines.length },
    { id: 'history' as Tab, label: t('Order history'), count: finished.length },
    { id: 'trades' as Tab, label: t('My trades'), count: completed.length },
    { id: 'balances' as Tab, label: t('Wallet balances'), count: 0 },
  ]);
  const list = $derived(tab === 'open' ? lines : (tab === 'history' ? finished : completed).map(o => orderLine(o, session.offers, buys)));
  // Written as the order book writes them, so an order reads the same in both.
  const shownMoney = $derived(effective(session.money, session.rates));
  const code = $derived(shownMoney === 'sol' ? 'SOL' : shownMoney.toUpperCase());
  const price = (sol: number) => shownMoney === 'sol' ? bookUnit(sol) : priceIn(sol, shownMoney, session.rates, settings.language);
  const total = (sol: number) => shownMoney === 'sol' ? solText(sol) : priceIn(sol, shownMoney, session.rates, settings.language);
  let section = $state<HTMLElement>();
  let tabsRow = $state<HTMLElement>();
  let headRow = $state<HTMLElement>();
  /** The order of the row pointed at in the book comes into view. */
  $effect(() => { if (session.linked?.from === 'book' && tab === 'open') see(session.linked.row); });
  const see = (row: string) => void tick().then(() => {
    const line = section?.querySelector<HTMLElement>(`[data-row="${row}"]`);
    if (section && line) reveal(section, line, (tabsRow?.offsetHeight ?? 0) + (headRow?.offsetHeight ?? 0));
  });
  /** Pointing at an order lights up its row in the book. */
  const point = (line: OrderLine) => line.row && tab === 'open' ? {
    onmouseenter: () => session.link(line.row, 'orders'), onmouseleave: () => session.link(undefined, 'orders'),
    onfocusin: () => session.link(line.row, 'orders'), onfocusout: () => session.link(undefined, 'orders'),
  } : {};
  function show(id: string) { session.link(undefined, 'orders'); open(id); }
  let withdrawing = $state<number>();
  /** Cancelled here: said at once, before the list catches up. */
  let cancelling = $state(idle());
  let asking = $state(false);
  let password = $state('');
  const holdings = $derived([['ORN', orn], ['SOL', sol]].filter((x): x is [string, string] => x[1] !== null));

  async function withdraw(id: number) {
    if (withdrawing !== id) { withdrawing = id; see(rowKey('sell', id)); return; }
    busy = true; problem = '';
    try {
      await session.service.cancelOffer(id, asking ? password : null);
      withdrawing = undefined; password = ''; asking = false; void session.refresh();
    } catch (error) {
      const failure = exchangeFailure(errorText(error), d);
      if (failure.ask) asking = true;
      problem = failure.text;
    } finally { busy = false; }
  }
  async function cancel(order: Order) {
    problem = '';
    // What cancelling brings is said under the order: that line comes into view too.
    if (cancelling.confirming !== order.id && order.offer) see(rowKey('sell', order.offer));
    const failed = await tapCancel(() => cancelling, order.id, () => session.service.cancel(order.id), next => cancelling = next);
    if (failed !== null) problem = exchangeFailure(errorText(failed), d).text;
    else if (cancelling.done.includes(order.id)) void session.refresh();
  }
</script>

{#snippet figures(line: OrderLine)}
  <span class="price">{price(line.price)}{#if shownMoney !== 'sol'}<small>{bookUnit(line.price)} SOL</small>{/if}</span>
  <span class="r">{ornText(line.orn, settings.language)}{#if line.filled > 0 && line.filled < line.total}<small>{d.format('{0} of {1} ORN filled',
    ornText(line.filled, settings.language), ornText(line.total, settings.language))}</small>{/if}</span>
  <span class="r">{total(line.sol)}{#if shownMoney !== 'sol'}<small>{solText(line.sol)} SOL</small>{/if}</span>
{/snippet}

<section aria-label={t('Your orders')} bind:this={section}>
  <nav class="kinds" data-sticky-header bind:this={tabsRow}>
    {#each tabs as item (item.id)}
      <button type="button" aria-pressed={tab === item.id} onclick={() => tab = item.id}>{item.label}{#if item.count}<sup>{item.count}</sup>{/if}</button>
    {/each}
  </nav>
  {#if session.recovered}
    <p class="note" role="status">
      <span>{d.format('Found {0} SOL left from an old buy order and sent it back to {1}.', session.recovered.sol, session.recovered.to)}</span>
      <button type="button" aria-label={t('Close')} onclick={() => session.dismissRecovered()}>×</button>
    </p>
  {/if}
  {#if tab === 'balances'}
    <div class="line bal head" aria-hidden="true"><span>{t('Asset')}</span><span class="r">{t('Balance')}</span></div>
    {#each holdings as [unit, amount] (unit)}
      <div class="line bal"><span class="title">{unit}</span><span class="r">{amount}</span></div>
      {#if unit === 'ORN' && session.inOrders}<div class="line bal"><span>{t('In sell orders')}</span><span class="r">{session.inOrders} ORN</span></div>{/if}
    {:else}<p class="none">—</p>{/each}
  {:else if !session.mine}
    <p class="none">{engineText(session.problem, d)}</p>
  {:else if !session.mine.signedIn}
    <p class="none">{t('Sign in to Orien Network under Community to use the exchange.')}</p>
  {:else if !list.length}
    <p class="none">{tab === 'open' ? t('No open orders') : tab === 'history' ? t('No finished swaps yet') : t('No trades yet')}</p>
  {:else}
    <div class="line head" data-sticky-header bind:this={headRow} aria-hidden="true"><span>{t('Order')}</span>
      <span>{d.format('Price ({0})', code)}{#if tab === 'open' && shownMoney !== 'sol'}<small>{t('Fixed in SOL')}</small>{/if}</span>
      <span class="r">{t('Size (ORN)')}</span><span class="r">{d.format('Total ({0})', code)}</span><span class="status">{t('Status')}</span><span></span><span></span></div>
    {#each list as line (line.id)}
      {@const { order, offer } = line}
      {@const sale = line.sale && (order && cancelling.done.includes(order.id) ? 'returning' : line.sale)}
      {@const back = sale === 'returning' || (sale && order?.problem) || (sale && (order ? cancelling.confirming === order.id || cancelling.working.includes(order.id) : withdrawing === offer?.id))}
      {#if order}
        {@const said = sale ? null : cancelStatus(cancelling, order.id, order.stage)}
        {@const button = order.canCancel && sale !== 'returning' ? cancelButton(cancelling, order.id, 'Cancel') : null}
        {@const held = !said && isHeld(order)}
        {@const going = said || back ? undefined : session.listing(order)}
        {@const free = held ? freeAt(order, Date.now() / 1000) : null}
        <div class="line {line.side}" class:live={!!line.row && !said && !held && !sale} class:linked={session.linked?.row === line.row && !!line.row} data-row={line.row} role="presentation"
          onclick={() => show(order.id)} {...point(line)}>
          <button class="title" aria-label={orderTitle(order, d)} onclick={e => { e.stopPropagation(); show(order.id); }}>{t(line.side === 'buy' ? 'Buy' : 'Sell')}</button>
          {@render figures(line)}
          <span class="status">{#if going}<Going listing={going}/>{:else}{sale ? saleLine(sale, order, d) : said ? t(said) : held ? t(heldStatus(order, Date.now() / 1000)) : line.row ? t('Live on the order book') : stageLine(order, d, true)}{/if}</span>
          <span class="acts" role="presentation" onclick={e => e.stopPropagation()}>
            {#if line.card && !said && sale !== 'returning'}<ShareOffer offer={line.card} solana={session.rates}/>{/if}
            {#if button}
              <button class="action" disabled={busy || button.disabled} aria-busy={cancelling.working.includes(order.id)} onclick={() => void cancel(order)} onblur={() => cancelling = stopAsking(cancelling, order.id)}>
                {t(button.label)}</button>
            {:else if free}
              <button class="action" disabled>{free.likely ? d.format('Cancel from {0}', clock(free.at, settings.language)) : t('Cancel')}</button>
            {/if}
          </span>
          {#if held || (!said && isSelling(order))}<div class="about"><Held {order}/></div>
          {:else if back}<p class="about">{saleNote(order, d)}</p>{/if}
          <ChevronRight size={14}/>
        </div>
      {:else if offer}
        {@const going = back ? undefined : offerListing(sale || undefined)}
        <div class="line mine {line.side}" class:live={!offer.offline && !sale} class:linked={session.linked?.row === line.row} data-row={line.row} role="presentation" {...point(line)}>
          <span class="title" title={offerTitle(offer, d)}>{t('Sell')}</span>
          {@render figures(line)}
          <span class="status">{#if going}<Going listing={going}/>{:else}{sale ? saleLine(sale, undefined, d) : offer.offline ? t('Seller offline') : t('Live on the order book')}{/if}</span>
          <span class="acts">
            {#if line.card}<ShareOffer offer={line.card} solana={session.rates}/>{/if}
            {#if sale !== 'returning'}<button class="action" disabled={busy} onclick={() => void withdraw(Number(offer.id))} onblur={() => { if (!asking) withdrawing = undefined; }}>
              {withdrawing === offer.id ? t('Tap again to withdraw') : t('Withdraw')}</button>{/if}
          </span>
          {#if back}<p class="about">{saleNote(undefined, d)}</p>{/if}
          <span></span>
        </div>
      {/if}
    {/each}
  {/if}
  {#if asking}
    <label class="field"><span>{t('Wallet password')}</span>
      <input type="password" bind:value={password} autocomplete="current-password" disabled={busy}
        onkeydown={e => { if (e.key === 'Enter' && withdrawing !== undefined) void withdraw(withdrawing); }}/></label>
  {/if}
  {#if problem}<p class="note" role="alert">{problem}</p>{/if}
</section>

<style>
  section { display: flex; flex-direction: column; height: 100%; min-height: 0; overflow-y: auto; font-size: 13px; font-variant-numeric: tabular-nums; }
  .kinds { display: flex; align-items: center; gap: 25px; flex: none; padding: 0 var(--gx); border-bottom: 1px solid var(--stroke); color: var(--dim); }
  .kinds button { position: relative; min-height: 42px; font-weight: 490; }
  .kinds button:hover, .kinds button[aria-pressed=true] { color: var(--ink); }
  .kinds button[aria-pressed=true]::after { content: ''; position: absolute; left: 0; right: 0; bottom: -1px; height: 2px; background: var(--accent); }
  sup { margin-left: 6px; font-size: 11px; color: var(--dim); vertical-align: baseline; }
  /* Only the status gives way to the buttons, so the figures stand in line from row to row. */
  .line { display: grid; flex: none; grid-template-columns: 74px 13% 12% 12% minmax(0, 1fr) auto 16px; align-items: center; gap: 14px; min-height: 46px; padding: 6px var(--gx); line-height: 1.35; border-bottom: 1px solid var(--divider); color: var(--dim); cursor: pointer; }
  .line.bal { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); cursor: default; }
  /* The headings stay under the tabs as the orders scroll. */
  .line.head { top: 43px; min-height: 33px; padding-block: 3px; font-size: 11.5px; cursor: default; }
  .line:not(.head):not(.bal):hover { background: var(--surface); }
  .line.linked, .line.linked:not(.head):not(.bal):hover { background: color-mix(in srgb, var(--accent) 24%, transparent); }
  .title { text-align: left; color: var(--ink); font-weight: 520; }
  .sell .title { color: color-mix(in srgb, var(--danger, #e5675d) 72%, var(--dim)); }
  .buy .title { color: color-mix(in srgb, var(--good) 78%, var(--dim)); }
  .r { text-align: right; }
  .line:not(.head):not(.bal) > .price, .line:not(.head):not(.bal) > .r { color: var(--ink); }
  .line:not(.head) > .price, .line:not(.head) > .r { white-space: nowrap; }
  small { display: block; white-space: normal; font-size: 11.5px; line-height: 1.3; color: var(--dim); }
  .status { padding-inline-start: 14px; }
  .line :global(svg) { color: var(--dim); }
  .acts { display: flex; align-items: center; justify-content: flex-end; gap: 8px; cursor: default; }
  .acts :global(.action) { min-height: 28px; }
  .acts :global(.action) { white-space: nowrap; }
  .about { grid-column: 2 / 7; grid-row: 2; margin: 0; padding-bottom: 8px; }
  p.about { margin-top: -8px; }
  .line.mine { cursor: default; }
  .field { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 42px; padding: 0 var(--gx); border-bottom: 1px solid var(--divider); color: var(--dim); }
  .field input { flex: 1; min-width: 0; text-align: right; outline: none; color: var(--ink); }
  .none { margin: 0; padding: 32px var(--gx); text-align: center; color: var(--dim); font-size: 12.5px; }
  .note { display: flex; justify-content: space-between; gap: 10px; margin: 0; padding: 10px var(--gx); color: var(--quiet); font-size: 12.5px; border-bottom: 1px solid var(--divider); }
  .note button { color: var(--dim); }
  /* Narrower, an order's status shows under its figures, and only when it is not simply waiting on the book. */
  @container (max-width: 876px) {
    .line:not(.bal) { grid-template-columns: 66px 15% 13% 18% minmax(0, 1fr) 14px; column-gap: 12px; row-gap: 3px; }
    .line .status { grid-area: 2 / 2 / auto / 5; padding: 0; font-size: 12px; }
    .line.head .status, .line.live .status { display: none; }
    .about { grid-column: 2 / 6; grid-row: 3; }
    p.about { margin-top: 0; font-size: 12px; }
    .acts { grid-column: 5; grid-row: 1 / span 2; }
    .acts :global(.action > span) { display: none; }
    .line > :global(:last-child) { grid-column: 6; grid-row: 1 / span 2; }
    .line.live .acts, .line.live > :global(:last-child) { grid-row: 1; }
  }
  /* Narrower still, what an order waits for and its longer buttons share the line under the figures. */
  @container (max-width: 640px) {
    .line:not(.bal) { grid-template-columns: 66px 17% 12% 17% minmax(0, 1fr) 14px; column-gap: 10px; }
    .line:not(.live) .status { grid-column-end: 4; }
    .line:not(.live) .acts { grid-area: 2 / 4 / auto / 6; }
  }
</style>
