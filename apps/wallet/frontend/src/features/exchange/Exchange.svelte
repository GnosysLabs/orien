<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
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
  let ticket = $state<Ticket>();
  let view = $state<'market' | 'orders'>('market');
  let tab = $state<Tab>('history');
  /** The order whose page is open. */
  let detail = $state<string>();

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
  const order = $derived(detail ? session.order(detail) : undefined);

  // The last day of trades: the price against where it stood, and the ORN that changed hands.
  const day = $derived.by(() => {
    const cut = (latest?.at ?? 0) - 86_400;
    const within = session.trades.filter(x => x.at >= cut);
    const first = within[within.length - 1];
    return {
      change: latest && first && within.length > 1 ? (latest.price / first.price - 1) * 100 : null,
      volume: within.reduce((sum, x) => sum + x.orn, 0),
    };
  });
  const options = $derived(moneyMenu(session.rates).map(code => ({
    value: code, label: code === 'sol' ? 'SOL' : `${name(code)} · ${code.toUpperCase()}`,
  })));
  function name(code: string) {
    try { return new Intl.DisplayNames(settings.language, { type: 'currency' }).of(code.toUpperCase()) ?? code.toUpperCase(); }
    catch { return code.toUpperCase(); }
  }

  export function refresh() { void session.refresh(); }
  export function keyboard(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    if (detail) detail = undefined;
    else exit();
  }
  onMount(() => {
    session.start();
    return () => session.stop();
  });

  function pick(row: Row, side: Side) {
    ticket?.fill(row, side);
  }
  function made(ids: string[]) {
    void refreshWallet?.();
    if (ids.length === 1) detail = ids[0];
    else { tab = 'sells'; view = 'orders'; }
  }
</script>

<div class="ex">
  <header data-tauri-drag-region>
    {@render menu()}
    {#if detail}
      <button class="icon" title={t('Back to Exchange')} aria-label={t('Back to Exchange')} onclick={() => detail = undefined}><ArrowLeft size={16}/></button>
      <button class="root" onclick={() => detail = undefined}>{t('Exchange')}</button><ChevronRight size={13}/>
      <strong>{order?.role === 'sell' ? t('Selling ORN') : t('Buying ORN')}</strong>
    {:else}
      <h1><ArrowLeftRight size={17}/>{t('Exchange')}</h1>
    {/if}
    <div class="drag" data-tauri-drag-region></div>
    {#if !detail}
      <Dropdown variant="compact" label={t('Currency')} value={shownMoney} options={options}
        text={shownMoney === 'sol' ? 'SOL' : shownMoney.toUpperCase()} onchange={(value: Money) => session.setMoney(value)}/>
    {/if}
    {@render banner?.(session.loading)}
  </header>
  <main aria-label={t('Exchange')}>
    {#if detail}
      <Detail {session} {order} back={() => detail = undefined}/>
    {:else}
      <dl class="facts">
        <div class="hero"><dt>{t('ORN price')}</dt><dd>{hero !== undefined ? price(hero) : '—'}</dd></div>
        <div><dt>{t('Last trade')}</dt><dd>{latest ? price(latest.price) : '—'}</dd></div>
        <div><dt>{t('Buy from')}</dt><dd>{ask !== undefined ? price(ask) : '—'}</dd></div>
        <div><dt>{t('Sell from')}</dt><dd>{bid !== undefined ? price(bid) : '—'}</dd></div>
        <div><dt>{t('24h change')}</dt><dd class:up={(day.change ?? 0) > 0} class:down={(day.change ?? 0) < 0}>{day.change === null ? '—' : (day.change >= 0 ? '+' : '') + day.change.toFixed(2) + '%'}</dd></div>
        <div><dt>{t('24h volume')}</dt><dd>{day.volume ? ornText(day.volume, settings.language, 0) : '—'} <small>ORN</small></dd></div>
      </dl>
      <nav class="sections">
        <button aria-pressed={view === 'market'} onclick={() => view = 'market'}>{t('Market')}</button>
        <button aria-pressed={view === 'orders'} onclick={() => view = 'orders'}>{t('Your orders')}{#if open}<sup>{open}</sup>{/if}</button>
        <span class="context">{t('On offer')} <b>{ornText(onOffer, settings.language, 0)} ORN</b>
          {#if solRate}<i></i>{t('1 SOL')} <b>{formatMoney(solRate, shownMoney === 'sol' ? 'usd' : shownMoney, settings.language)}</b>{/if}</span>
      </nav>
      {#if view === 'market'}
        <div class="trade">
          <div class="left">
            <div class="cell chart"><Chart {session}/></div>
            <div class="cell book"><OrderBook {session} {pick}/></div>
          </div>
          <div class="right">
            <div class="cell ticket"><Ticket bind:this={ticket} {session} orn={snapshot.overview.balance} {sol} own={snapshot.solanaAddress ?? null} done={made}/></div>
            <div class="cell trades"><Trades {session}/></div>
          </div>
        </div>
      {:else}
        <Orders {session} bind:tab open={id => detail = id}/>
      {/if}
      {#if session.problem && !session.book}<p class="problem" role="alert">{session.problem}</p>{/if}
    {/if}
  </main>
</div>

<style>
  .ex { --gx: clamp(18px, 2vw, 26px); height: 100%; display: grid; grid-template-rows: 50px minmax(0, 1fr); container-type: inline-size;
    font-size: 13px; font-variant-numeric: tabular-nums; }
  header, h1 { display: flex; align-items: center; gap: 9px; }
  header { border-bottom: 1px solid var(--stroke); padding: 0 20px 0 var(--traffic, 26px); color: var(--dim); }
  h1, strong, .root { font-size: 13px; font-weight: 540; color: var(--ink); }
  .root { color: var(--dim); }
  .root:hover { color: var(--ink); }
  .drag { flex: 1; align-self: stretch; }
  main { min-height: 0; margin-left: var(--inset, 0px); display: flex; flex-direction: column; overflow: hidden; }

  .facts { display: grid; grid-template-columns: 1.3fr repeat(5, minmax(0, 1fr)); margin: 0; padding: 16px 0 15px; border-bottom: 1px solid var(--stroke); flex: none; }
  .facts div { padding-left: clamp(14px, 1.8vw, 30px); min-width: 0; }
  .facts div:first-child { padding-left: var(--gx); }
  .facts div + div { border-left: 1px solid var(--stroke); }
  dt { font-size: 12.5px; color: var(--dim); margin-bottom: 4px; white-space: nowrap; }
  dd { margin: 0; font-size: clamp(17px, 1.5vw, 21px); font-weight: 505; line-height: 1.3; letter-spacing: -.03em; color: var(--ink); white-space: nowrap; }
  .hero dd { font-size: clamp(22px, 2vw, 28px); letter-spacing: -.035em; }
  dd small { color: var(--dim); font-size: 13px; font-weight: 430; letter-spacing: -.01em; }
  dd.up { color: var(--good); }
  dd.down { color: var(--danger, #e5675d); }

  .sections { display: flex; align-items: center; gap: 25px; padding: 0 var(--gx); border-bottom: 1px solid var(--stroke); color: var(--dim); flex: none; }
  .sections button { position: relative; min-height: 45px; font-weight: 490; }
  .sections button:hover, .sections button[aria-pressed=true] { color: var(--ink); }
  .sections button[aria-pressed=true]::after { content: ''; position: absolute; left: 0; right: 0; bottom: -1px; height: 2px; background: var(--accent); }
  sup { margin-left: 6px; font-size: 11px; color: var(--dim); vertical-align: baseline; }
  .context { margin-left: auto; display: flex; align-items: center; gap: 7px; font-size: 12px; white-space: nowrap; }
  .context b { font-weight: 520; color: var(--ink); }
  .context i { width: 1px; height: 12px; margin: 0 6px; background: var(--stroke); }

  .trade { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) clamp(330px, 31%, 420px); }
  .left, .right { display: grid; min-height: 0; min-width: 0; }
  .left { grid-template-rows: minmax(0, 1.05fr) minmax(0, 1fr); border-right: 1px solid var(--stroke); }
  .right { grid-template-rows: auto minmax(0, 1fr); }
  .cell { min-height: 0; min-width: 0; overflow: hidden; }
  .chart, .ticket { border-bottom: 1px solid var(--stroke); }
  .ticket { overflow-y: auto; overscroll-behavior: contain; }
  .problem { margin: 0; padding: 12px var(--gx); color: var(--quiet); }

  @container (max-width: 760px) {
    main { overflow-y: auto; }
    .facts { grid-template-columns: repeat(3, minmax(0, 1fr)); row-gap: 14px; }
    .facts div:nth-child(4) { border-left: 0; padding-left: var(--gx); }
    .trade { display: flex; flex-direction: column; flex: none; }
    .left, .right { display: contents; }
    .chart { order: 1; height: 320px; }
    .ticket { order: 2; overflow: visible; }
    .book { order: 3; height: 400px; border-bottom: 1px solid var(--stroke); }
    .trades { order: 4; height: 420px; }
    .context { display: none; }
  }
  @container (max-width: 480px) {
    .facts { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .facts div:nth-child(odd) { border-left: 0; padding-left: var(--gx); }
    .facts div:nth-child(even) { padding-left: clamp(14px, 4vw, 24px); border-left: 1px solid var(--stroke); }
  }
</style>
