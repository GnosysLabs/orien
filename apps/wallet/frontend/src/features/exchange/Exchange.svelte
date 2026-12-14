<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import Dropdown from '../../components/Dropdown.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { isFinished } from '../../services/exchange.ts';
  import { bookRows, effective, menu as moneyMenu, money as formatMoney, ornText, priceIn, rateOf, type Money, type Row, type Side } from '../../services/market.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import Chart from './Chart.svelte';
  import Detail from './Detail.svelte';
  import OrderBook from './OrderBook.svelte';
  import Orders, { type Tab } from './Orders.svelte';
  import type { ExchangeSession } from './session.svelte.ts';
  import Ticket from './Ticket.svelte';
  import Trades from './Trades.svelte';

  let { session, snapshot, menu, banner, exit, refreshWallet }: {
    session: ExchangeSession; snapshot: Snapshot; menu: Snippet; banner?: Snippet<[boolean?, boolean?]>;
    exit: () => void; refreshWallet?: () => Promise<void> | undefined;
  } = $props();
  const { t, settings } = display();
  let width = $state(1200);
  let ticket = $state<Ticket>();
  let deck = $state(false);
  let tab = $state<Tab>('history');
  /** The order whose page is open. */
  let detail = $state<string>();

  // The window's room, not the screen's: the side bar takes some of it.
  const wide = $derived(width >= 860);
  const inline = $derived(width >= 1060);
  const book = $derived(bookRows(session.book?.offers ?? [], session.sales));
  const shownMoney = $derived(effective(session.money, session.rates));
  const price = (sol: number) => priceIn(sol, shownMoney, session.rates, settings.language);
  const latest = $derived(session.trades[0]);
  const ask = $derived(book.asks[0]?.price), bid = $derived(book.bids[0]?.price);
  const hero = $derived(ask ?? bid ?? latest?.price);
  const onOffer = $derived([...book.asks, ...book.bids].reduce((sum, r) => sum + r.orn, 0));
  const solRate = $derived(rateOf(session.rates, shownMoney) ?? session.rates.usd ?? null);
  const open = $derived(session.orders.filter(o => !isFinished(o)).length);
  const sol = $derived(snapshot.otherAssets?.find(a => a.unit === 'SOL')?.balance ?? null);
  const options = $derived(moneyMenu(session.rates).map(code => ({
    value: code, label: code === 'sol' ? 'SOL' : `${name(code)} · ${code.toUpperCase()}`,
  })));
  function name(code: string) {
    try { return new Intl.DisplayNames(settings.language, { type: 'currency' }).of(code.toUpperCase()) ?? code.toUpperCase(); }
    catch { return code.toUpperCase(); }
  }
  const stats = $derived([
    { label: t('Last trade'), value: latest ? price(latest.price) : '—' },
    { label: t('Buy from'), value: ask !== undefined ? price(ask) : '—' },
    { label: t('Sell from'), value: bid !== undefined ? price(bid) : '—' },
    ...(wide ? [] : [
      { label: t('On offer'), value: ornText(onOffer, settings.language) + ' ORN' },
      { label: t('1 SOL'), value: solRate ? formatMoney(solRate, shownMoney === 'sol' ? 'usd' : shownMoney, settings.language) : '—' },
    ]),
  ]);

  export function refresh() { void session.refresh(); }
  export function keyboard(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    if (deck) deck = false;
    else if (detail) detail = undefined;
    else exit();
  }
  onMount(() => {
    session.start();
    return () => session.stop();
  });

  function pick(row: Row, side: Side) {
    detail = undefined;
    ticket?.fill(row, side);
  }
  function made(ids: string[]) {
    void refreshWallet?.();
    if (ids.length === 1) detail = ids[0];
    else { tab = 'sells'; deck = true; }
  }
  function show(id: string) { deck = false; detail = id; }
</script>

{#snippet strip()}
  <div class="strip" class:inline aria-label={t('ORN price')}>
    <div class="price"><span class="label">{t('ORN price')}</span>
      <b>{hero !== undefined ? price(hero) : '—'}<small>{t('per ORN')}</small></b></div>
    {#each stats as stat}<div class="stat"><span class="label">{stat.label}</span><b>{stat.value}</b></div>{/each}
  </div>
{/snippet}

<div class="exchange" bind:clientWidth={width}>
  <header data-tauri-drag-region>
    {@render menu()}
    <h1><ArrowLeftRight size={17}/>{t('Exchange')}</h1>
    {#if inline}{@render strip()}{:else}<div class="drag" data-tauri-drag-region></div>{/if}
    <button class="pill" onclick={() => { tab = wide ? 'history' : 'recent'; deck = true; }}>{t('Your orders')}{#if open}<b>{open}</b>{/if}</button>
    <div class="money"><Dropdown variant="compact" label={t('Currency')} value={shownMoney} options={options}
      text={shownMoney === 'sol' ? 'SOL' : shownMoney.toUpperCase()} onchange={(value: Money) => session.setMoney(value)}/></div>
    {@render banner?.(session.loading)}
  </header>
  <main class:wide>
    {#if !inline}{@render strip()}{/if}
    <div class="panel">
      {#if detail}
        <Detail {session} order={session.order(detail)} back={() => detail = undefined}/>
      {:else}
        <div class="grid" class:wide>
          <div class="left">
            <div class="part chart"><Chart {session}/></div>
            <div class="part book"><OrderBook {session} {pick}/></div>
          </div>
          <div class="right">
            <div class="part ticket"><Ticket bind:this={ticket} {session} orn={snapshot.overview.balance} {sol} own={snapshot.solanaAddress ?? null} done={made}/></div>
            {#if wide}<div class="part trades"><Trades {session}/></div>{/if}
          </div>
        </div>
      {/if}
    </div>
    {#if session.problem && !session.book}<p class="problem" role="alert">{session.problem}</p>{/if}
  </main>
</div>
{#if deck}
  <Orders {session} bind:tab recents={!wide} open={show} close={() => deck = false}/>
{/if}

<style>
  .exchange { height: 100%; display: grid; grid-template-rows: auto minmax(0, 1fr); font-size: 13px; container-type: inline-size; }
  header, h1 { display: flex; align-items: center; gap: 9px; }
  header { padding: 8px 20px 8px var(--traffic, 26px); min-height: 50px; color: var(--dim); }
  .drag { flex: 1; align-self: stretch; }
  h1 { color: var(--ink); font-weight: 580; font-size: 15px; letter-spacing: -.01em; }
  main { min-height: 0; margin-left: var(--inset, 0px); padding: 0 20px 20px; display: flex; flex-direction: column; gap: 12px; overflow-y: auto; }
  main.wide { overflow: hidden; }
  .pill { display: inline-flex; align-items: center; gap: 8px; height: 32px; padding: 0 14px; border-radius: 999px; border: 1px solid var(--stroke); background: var(--surface); color: var(--ink); font-size: 12.5px; font-weight: 560; white-space: nowrap; }
  .pill:hover { background: var(--selected); }
  .pill b { display: inline-grid; place-items: center; min-width: 18px; height: 18px; padding: 0 5px; border-radius: 9px; background: var(--ink); color: var(--background); font-size: 11px; font-weight: 650; }
  .money :global(.select) { height: 32px; padding: 0 12px; border-radius: 999px; border: 1px solid var(--stroke); background: var(--surface); color: var(--ink); font-size: 12.5px; font-weight: 560; }

  /* The ORN price, as a strip: it sits in the top row when there is room for it. */
  .strip { display: flex; align-items: center; gap: 0; flex: none; min-height: 64px; padding: 0 22px; color: #17171c;
    border-radius: 18px; flex-wrap: wrap; row-gap: 8px;
    background: linear-gradient(100deg, color-mix(in srgb, var(--accent) 42%, #fff), color-mix(in srgb, var(--good) 42%, #fff) 52%, color-mix(in srgb, var(--secondary, var(--accent)) 46%, #fff)); }
  .strip.inline { flex: 1; min-width: 0; margin-inline: 14px; min-height: 66px; flex-wrap: nowrap; padding-block: 0; }
  .strip div { display: grid; gap: 2px; padding: 8px 0; min-width: 0; }
  .strip .stat { padding-inline: 22px; border-left: 1px solid #17171c24; margin-left: 22px; flex: 1; }
  .strip .stat:nth-of-type(1) { margin-left: 26px; }
  .label { font-size: 10.5px; font-weight: 600; letter-spacing: .09em; text-transform: uppercase; opacity: .62; white-space: nowrap; }
  .strip b { font-size: 15px; font-weight: 640; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .strip .price b { font-size: 26px; font-weight: 520; letter-spacing: -.02em; }
  .strip small { margin-left: 8px; font-size: 12px; font-weight: 450; opacity: .6; letter-spacing: 0; }

  .panel { flex: 1; min-height: 0; border: 1px solid var(--stroke); border-radius: 22px; background: var(--surface); overflow: hidden; }
  main:not(.wide) .panel { flex: none; overflow: visible; }
  .grid { height: 100%; display: flex; flex-direction: column; }
  .grid.wide { display: grid; grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr); }
  .left, .right { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  .grid.wide .right { border-left: 1px solid var(--divider); }
  .part { min-height: 0; min-width: 0; }
  .grid.wide .chart { flex: 1.13 1 0; border-bottom: 1px solid var(--divider); }
  .grid.wide .book { flex: 1 1 0; min-height: 170px; }
  .grid.wide .ticket { flex: 0 1 auto; overflow-y: auto; overscroll-behavior: contain; border-bottom: 1px solid var(--divider); }
  .grid.wide .trades { flex: 1 1 0; min-height: 150px; }
  .grid:not(.wide) .chart { height: 320px; border-bottom: 1px solid var(--divider); }
  .grid:not(.wide) .book { height: 380px; border-bottom: 1px solid var(--divider); }
  .problem { margin: 0; padding: 10px 12px; background: var(--surface); border-radius: 8px; color: var(--quiet); }
</style>
