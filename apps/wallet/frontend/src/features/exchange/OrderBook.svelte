<script lang="ts">
  import { tick, untrack } from 'svelte';
  import Share2 from '@lucide/svelte/icons/share-2';
  import { display } from '../../preferences.svelte.ts';
  import { ago } from './clock.ts';
  import { bookRows, bookTotal, bookUnit, effective, offerSales, ornText, pressure, priceIn, reach, spread, stacked, volumeIn, type Reach, type Row, type Side } from '../../services/market.ts';
  import { sharing } from '../collectables/share.ts';
  import OfferSheet from './OfferSheet.svelte';
  import { reveal, rowKey } from './openOrders.ts';
  import type { ExchangeSession } from './session.svelte.ts';
  import { rowCard, type BoardOffer } from './share.ts';

  // As an exchange shows it: sell orders above, the cheapest nearest the
  // middle, the price between, buy orders below. An order fills the form with
  // everything down to it, or is shared. One of the person's own shows itself under Open orders.
  let { session, fresh, pick, own }: { session: ExchangeSession; fresh?: ReadonlySet<string>; pick: (row: Row, side: Side, through: Reach) => void; own: () => void } = $props();
  const d = display();
  const { t, format, settings } = d;
  let asksList = $state<HTMLDivElement>();
  let bidsList = $state<HTMLDivElement>();
  const scope = sharing();
  const share = $derived(!!scope?.send && !!scope.viewer);
  // Kept as it was when its sheet opened, even when the order leaves the book meanwhile.
  let sharingNow = $state.raw<BoardOffer>();

  const book = $derived(bookRows(session.book?.offers ?? [], session.offersKnown ? offerSales(session.offers) : session.sales));
  const shownMoney = $derived(effective(session.money, session.rates));
  const code = $derived(shownMoney === 'sol' ? 'SOL' : shownMoney.toUpperCase());
  const price = (sol: number) => priceIn(sol, shownMoney, session.rates, settings.language);
  const unit = (sol: number) => shownMoney === 'sol' ? bookUnit(sol) : price(sol);
  // A long total goes without its cents, so it never runs into the size beside it.
  const total = (sol: number) => {
    if (shownMoney === 'sol') return bookTotal(sol);
    const text = price(sol);
    return text.length > 10 ? volumeIn(sol, shownMoney, session.rates, settings.language) : text;
  };
  const levels = $derived(stacked(book));
  /** What a click on an order would trade, as its hover text says it: the total of every order
   *  down to it at its own price, and the worst of those prices. */
  const says = (row: Row, side: Side) => {
    if (row.mine) return t('Your offer');
    if (row.offline) return undefined;
    const to = reach(side === 'buy' ? book.asks : book.bids, row);
    const text = format(side === 'buy' ? 'Buy {0} ORN for about {1}, at {2} or better' : 'Sell {0} ORN for about {1}, at {2} or better',
      ornText(to.orn, settings.language, 4), shownMoney === 'sol' ? bookTotal(to.sol) + ' SOL' : price(to.sol), price(to.price));
    return to.short ? text + '\n' + t(side === 'buy' ? 'One buy takes at most 5 offers. Buy again for the rest.' : 'One sale fills at most 5 buy orders. Sell again for the rest.') : text;
  };
  /** Placed since the person last looked: by its side and number, as the sidebar's dot knows it. */
  const isNew = (row: Row, side: Side) => !row.mine && !!fresh?.has(side + row.id);
  const hover = (row: Row, side: Side, as: Side) => [isNew(row, side) && t('New order'), says(row, as)].filter(Boolean).join('\n') || undefined;
  const balance = $derived(pressure(book));
  const gap = $derived(spread(book));
  const latest = $derived(session.trades[0]);
  const middle = $derived(latest ? price(latest.price) : book.asks[0] ? price(book.asks[0].price) : '—');
  const note = $derived(gap
    ? format('Spread {0}', price(gap.amount)) + ` (${gap.percent.toFixed(1)}%)`
    : latest ? format('Last swap · {0}', ago(latest.at, d)) : t('No trades yet'));
  const views = [['all', 'Buy and sell orders'], ['buy', 'Buy orders only'], ['sell', 'Sell orders only']] as const;
  // The cheapest sell order shows, beside the price.
  $effect(() => { void book; void session.bookView; void tick().then(() => { if (asksList) asksList.scrollTop = asksList.scrollHeight; untrack(find); }); });
  // And it stays there while the book gets shorter or taller.
  let lowest = true;
  $effect(() => {
    const list = asksList;
    if (!list) return;
    const scrolled = () => lowest = list.scrollTop + list.clientHeight > list.scrollHeight - 2;
    const watch = new ResizeObserver(() => { if (lowest) list.scrollTop = list.scrollHeight; });
    list.addEventListener('scroll', scrolled, { passive: true });
    watch.observe(list);
    return () => { watch.disconnect(); list.removeEventListener('scroll', scrolled); };
  });
  /** The row of the order pointed at under Open orders comes into view. */
  function find() {
    if (session.linked?.from !== 'orders') return;
    for (const list of [asksList, bidsList]) {
      const row = list?.querySelector<HTMLElement>(`[data-row="${session.linked.row}"]`);
      if (list && row) reveal(list, row);
    }
  }
  $effect(find);
  /** Pointing at one of the person's own rows lights up its order. */
  const point = (row: Row, side: Side) => row.mine ? {
    onmouseenter: () => session.link(rowKey(side, row.id), 'book'), onmouseleave: () => session.link(undefined, 'book'),
    onfocusin: () => session.link(rowKey(side, row.id), 'book'), onfocusout: () => session.link(undefined, 'book'),
  } : {};
  function choose(row: Row, side: Side) {
    if (row.mine) { own(); session.link(rowKey(side === 'buy' ? 'sell' : 'buy', row.id), 'book'); }
    else pick(row, side, reach(side === 'buy' ? book.asks : book.bids, row));
  }
</script>

{#snippet shareRow(row: Row, side: Side)}
  {#if share}<button type="button" class="share" title={t('Share offer')} aria-label={t('Share offer')} aria-haspopup="dialog"
    onclick={() => sharingNow = rowCard(row, side)}><Share2 size={13}/></button>{/if}
{/snippet}

<section class:shares={share} aria-label={t('Order book')}>
  <header><strong>{t('Order book')}</strong>
    <div class="views" role="group" aria-label={t('Order book')}>
      {#each views as [view, label] (view)}
        <button type="button" title={t(label)} aria-label={t(label)} aria-pressed={session.bookView === view} onclick={() => session.setBookView(view)}>
          <i class="sell" class:out={view === 'buy'}></i><i class="buy" class:out={view === 'sell'}></i>
        </button>
      {/each}
    </div>
  </header>
  <div class="cols" aria-hidden="true">
    <span>{format('Price ({0})', code)}</span><span>{t('Size (ORN)')}</span><span>{t('Cumulative')}</span>
  </div>
  {#if session.bookView !== 'buy'}<div class="asks" bind:this={asksList}>
    {#each [...levels.asks].reverse() as { row, total: sum, share } (row.id)}
      <div class="line" role="presentation" data-row={rowKey('sell', row.id)} {...point(row, 'sell')}><button type="button" class="row ask" class:mine={row.mine} class:new={isNew(row, 'sell')}
        class:linked={session.linked?.row === rowKey('sell', row.id)} class:off={row.offline} title={hover(row, 'sell', 'buy')}
        disabled={row.offline && !row.mine} onclick={() => choose(row, 'buy')}>
        <i style:width={(share * 100).toFixed(1) + '%'} aria-hidden="true"></i>
        <span class="price">{unit(row.price)}</span><span class="num">{ornText(row.orn, settings.language)}</span><span class="num dim">{total(sum)}</span>
        {#if row.offline}<em class="tag">{t('Seller offline')}</em>{/if}
      </button>{@render shareRow(row, 'sell')}</div>
    {:else}<p class="none">{t('No open sell offers right now')}</p>{/each}
  </div>{/if}
  <div class="middle"><b>{middle}</b><span>{note}</span></div>
  {#if session.bookView !== 'sell'}<div class="bids" bind:this={bidsList}>
    {#each levels.bids as { row, total: sum, share } (row.id)}
      <div class="line" role="presentation" data-row={rowKey('buy', row.id)} {...point(row, 'buy')}><button type="button" class="row bid" class:mine={row.mine} class:new={isNew(row, 'buy')}
        class:linked={session.linked?.row === rowKey('buy', row.id)} title={hover(row, 'buy', 'sell')} onclick={() => choose(row, 'sell')}>
        <i style:width={(share * 100).toFixed(1) + '%'} aria-hidden="true"></i>
        <span class="price">{unit(row.price)}</span><span class="num">{ornText(row.orn, settings.language)}</span><span class="num dim">{total(sum)}</span>
      </button>{@render shareRow(row, 'buy')}</div>
    {:else}<p class="none">{t('No open buy offers right now')}</p>{/each}
  </div>{/if}
  {#if balance}
    <div class="pressure" title={`${t('B')} ${balance.buy}% · ${balance.sell}% ${t('S')}`}>
      <span><b>{t('B')}</b> {balance.buy}%</span>
      <div class="bar" aria-hidden="true"><i class="buy" style:width={balance.buy + '%'}></i><i class="sell" style:width={balance.sell + '%'}></i></div>
      <span>{balance.sell}% <b>{t('S')}</b></span>
    </div>
  {/if}
</section>
{#if sharingNow}<OfferSheet offer={sharingNow} solana={session.rates} close={() => sharingNow = undefined}/>{/if}

<style>
  section { container-type: inline-size; display: flex; flex-direction: column; min-height: 0; height: 100%; font-size: 12.5px; font-variant-numeric: tabular-nums; }
  header { flex: none; display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 9px var(--gx) 5px; }
  /* Which orders show: both sides, only buys, only sells. Each button is a small book in that view. */
  .views { flex: none; display: flex; gap: 2px; margin-inline-end: -7px; }
  .views button { display: grid; align-content: center; justify-items: center; gap: 2px; width: 28px; height: 26px; opacity: .6; }
  .views button:hover, .views button:focus-visible { opacity: 1; }
  .views button[aria-pressed='true'] { background: var(--selected); opacity: 1; }
  .views i { display: block; width: 14px; height: 5px; }
  .views .sell { background: color-mix(in srgb, var(--danger, #e5675d) 72%, var(--dim)); }
  .views .buy { background: color-mix(in srgb, var(--good) 78%, var(--dim)); }
  .views .out { opacity: .25; }
  strong { font-size: 13px; font-weight: 520; color: var(--ink); }
  .cols, .row { display: grid; grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr) minmax(0, 1fr); gap: 10px; padding-inline: var(--gx); }
  .cols { flex: none; padding-block: 7px; border-bottom: 1px solid var(--divider); font-size: 11.5px; color: var(--dim); }
  .cols span { white-space: nowrap; }
  .cols span:nth-child(n+2), .num { text-align: right; }
  @container (max-width: 251px) { .cols, .row, header, .middle, .pressure, .none { --gx: 14px; gap: 6px; font-size: 12px; } header { font-size: 13px; }
    .cols, .row { grid-template-columns: minmax(0, 1.05fr) minmax(0, .95fr) minmax(0, 1.1fr); } .cols { align-items: end; } .cols span { white-space: normal; } .num { justify-self: end; } }
  .asks, .bids { display: flex; flex-direction: column; flex: 1 1 0; min-height: 0; overflow-y: auto; overscroll-behavior: contain; }
  .asks > :first-child { margin-top: auto; }
  .asks > *, .bids > * { flex: none; }
  .row { position: relative; isolation: isolate; align-items: center; width: 100%; min-height: 29px; align-content: center; text-align: left; color: var(--quiet); border-bottom: 1px solid var(--divider); }
  .line { position: relative; }
  /* Each order's share button sits past its numbers, over the row's own background. */
  .shares .cols, .shares .row { padding-inline-end: 34px; }
  .share { position: absolute; inset-block: 0; inset-inline-end: 0; z-index: 2; display: grid; place-items: center; width: 32px; color: var(--dim); opacity: .6; }
  @container (max-width: 251px) { .shares .cols, .shares .row { padding-inline-end: 28px; } .share { width: 27px; } }
  .line:hover .share { opacity: 1; }
  .share:hover, .share:focus-visible { color: var(--ink); opacity: 1; }
  .row > span { position: relative; z-index: 1; white-space: nowrap; }
  .row:enabled:hover { background: var(--surface); }
  .row:disabled { cursor: default; opacity: 1; }
  .row.off > span { opacity: .5; }
  /* The person's own orders carry a bar at the edge, and those new since the last visit a yellow one. */
  .row.mine { background: color-mix(in srgb, var(--accent) 7%, transparent); }
  .row.mine::before { content: ''; position: absolute; inset-block: 0; inset-inline-start: 0; width: 3px; background: var(--accent); }
  section { --new: #ffd84d; }
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) section { --new: #e0a800; }
  .row.new { background: color-mix(in srgb, var(--new) 8%, transparent); }
  .row.new::before { content: ''; position: absolute; inset-block: 0; inset-inline-start: 0; width: 3px; background: var(--new); }
  .row.linked, .row.linked:enabled:hover { background: color-mix(in srgb, var(--accent) 24%, transparent); }
  .tag { grid-column: 1 / -1; position: relative; z-index: 1; margin: -4px 0 4px; font-style: normal; font-size: 10.5px; line-height: 1.2; color: var(--dim); }
  .row > i { position: absolute; inset: 0 0 0 auto; z-index: 0; pointer-events: none; opacity: .13; }
  .ask > i { background: var(--danger, #e5675d); }
  .bid > i { background: var(--good); }
  .price { font-weight: 480; }
  .ask .price { color: color-mix(in srgb, var(--danger, #e5675d) 72%, var(--dim)); }
  .bid .price { color: color-mix(in srgb, var(--good) 78%, var(--dim)); }
  .dim { color: var(--dim); }
  .middle { flex: none; display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 8px; padding: 9px var(--gx); border-bottom: 1px solid var(--stroke); }
  /* With only sells showing, the price sits right on the line below it. */
  .middle:has(+ .pressure) { border-bottom: 0; }
  .middle b { font-size: 15px; font-weight: 520; color: var(--ink); letter-spacing: -.02em; }
  .middle span { font-size: 12px; color: var(--dim); }
  .pressure { flex: none; display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 10px; padding: 0 var(--gx); min-height: 36px; border-top: 1px solid var(--stroke); font-size: 11.5px; color: var(--dim); }
  .pressure b { font-weight: 560; color: var(--quiet); }
  .bar { display: flex; height: 3px; gap: 2px; }
  .bar i { display: block; height: 100%; min-width: 0; }
  .bar .buy { background: color-mix(in srgb, var(--good) 62%, var(--dim)); }
  .bar .sell { background: color-mix(in srgb, var(--danger, #e5675d) 62%, var(--dim)); }
  .none { margin: 0; padding: 14px var(--gx); font-size: 12px; color: var(--dim); }
</style>
