<script lang="ts">
  import { onMount, untrack, type Snippet } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Dropdown from '../../components/Dropdown.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { dayStats, effective, menu as moneyMenu, moneyName, ornText, priceIn, volumeIn, type Money, type Reach, type Row, type Side } from '../../services/market.ts';
  import type { Order } from '../../services/exchange.ts';
  import type { SwapCoin } from '../../services/payments.ts';
  import type { Snapshot, WalletControls } from '../../services/wallet.ts';
  import Chart from './Chart.svelte';
  import Grip from './Grip.svelte';
  import Detail from './Detail.svelte';
  import OrderBook from './OrderBook.svelte';
  import Orders, { type Tab } from './Orders.svelte';
  import Others from './Others.svelte';
  import type { ExchangeSession } from './session.svelte.ts';
  import type { BoardOffer } from './share.ts';
  import { lines, track } from './sizes.ts';
  import Ticket from './Ticket.svelte';
  import Trades from './Trades.svelte';
  import TradesGoal from './TradesGoal.svelte';
  import { engineText } from './engine.ts';

  let { session, fresh, snapshot, menu, banner, exit, refreshWallet, others, usdt, swap }: {
    session: ExchangeSession; /** Orders new since the last visit, to mark in the book. */ fresh?: ReadonlySet<string>; snapshot: Snapshot; others?: NonNullable<WalletControls['exchanges']>; menu: Snippet; banner?: Snippet<[boolean?, boolean?]>;
    exit: () => void; refreshWallet?: () => Promise<void> | undefined;
    /** USDT's balance, from the portfolio client. */
    usdt?: () => Promise<string>;
    /** Opens the wallet's swap, paying this stablecoin for SOL, the amount filled in when known. */
    swap?: (coin: SwapCoin, amount?: string) => void;
  } = $props();
  const d = display();
  const { t, settings } = d;
  let ticket = $state<Ticket>();
  let tab = $state<Tab>('open');
  let more = $state(false);
  /** The order whose page is open. */
  let detail = $state<string>();

  const shownMoney = $derived(effective(session.money, session.rates));
  const price = (sol: number) => priceIn(sol, shownMoney, session.rates, settings.language);
  const latest = $derived(session.trades[0]);
  const sol = $derived(snapshot.otherAssets?.find(a => a.unit === 'SOL')?.balance ?? null);
  // Stablecoins a buy short of SOL can swap from. USDT is read again when the
  // wallet's Solana balances move, as they do after a swap.
  const usdc = $derived(snapshot.otherAssets?.find(a => a.unit === 'USDC')?.balance ?? null);
  let usdtHeld = $state<string | null>(null);
  $effect(() => {
    const read = swap && usdt;
    void sol; void usdc;
    if (!read) { usdtHeld = null; return; }
    let current = true;
    read().then(value => { if (current) usdtHeld = value; }, () => {});
    return () => { current = false; };
  });
  const coins = $derived<{ unit: SwapCoin; balance: string | null }[]>([{ unit: 'USDT', balance: usdtHeld }, { unit: 'USDC', balance: usdc }]);
  // The page keeps showing the last thing it knew while a refresh is under way,
  // so it never goes blank mid-trade.
  let last = $state<{ for: string; order: Order }>();
  const found = $derived(detail ? session.order(detail) : undefined);
  $effect(() => { if (detail && found) last = { for: detail, order: found }; });
  const order = $derived(found ?? (detail && last?.for === detail ? last.order : undefined));
  // The wallet's balance follows as soon as ORN are locked, sold or given back.
  let free: string | undefined;
  $effect(() => {
    const now = session.sellable?.free, before = free;
    free = now;
    if (before !== undefined && now !== before) untrack(() => void refreshWallet?.());
  });
  // The 24 hours up to now, as exchanges count them: where the price moved, its range and what
  // changed hands. The clock moves on so a quiet hour lets old trades fall out of the window.
  let now = $state(Date.now() / 1000);
  const day = $derived(dayStats(session.trades, now));
  const sign = (n: number) => (n > 0 ? '+' : '') + n.toFixed(2) + '%';
  const options = $derived(moneyMenu(session.rates).map(code => ({
    value: code, label: code === 'sol' ? 'SOL' : `${moneyName(code, settings.language)} · ${code.toUpperCase()}`,
  })));

  // The lines the person moved; the others keep the page's own layout.
  const moved = $derived(lines.filter(line => session.sizes[line] !== undefined));
  const tracks = $derived(moved.map(line => `--${line}: ${track(line, session.sizes[line]!)}`).join('; '));

  export function refresh() { void session.refresh(); }
  /** The Buy side of the form, as after a swap into SOL. */
  export function buy() {
    detail = undefined;
    ticket?.buy();
  }
  /** An offer shared in a chat or Community, filled in to look over. Only that offer is traded with. */
  export function take(shared: BoardOffer) {
    detail = undefined;
    ticket?.fill({ id: shared.offer, price: shared.price, orn: shared.orn, sol: shared.sol, name: shared.name, depth: 1 }, shared.side === 'sell' ? 'buy' : 'sell');
  }
  export function keyboard(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    if (detail) detail = undefined;
    else exit();
  }
  onMount(() => {
    session.start();
    const clock = setInterval(() => now = Date.now() / 1000, 30_000);
    return () => { clearInterval(clock); session.stop(); };
  });

  function pick(row: Row, side: Side, through: Reach) {
    ticket?.fill(row, side, through);
  }
  function made(ids: string[]) {
    void refreshWallet?.();
    if (ids.length === 1) detail = ids[0];
    else tab = 'open';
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
    {#if session.goal.goal}<TradesGoal goal={session.goal}/>{:else}<div class="drag" data-tauri-drag-region></div>{/if}
    {@render banner?.(session.loading)}
  </header>
  <main aria-label={t('Exchange')}>
    {#if detail}
      <Detail {session} {order} gone={!found && !!session.mine?.signedIn} back={() => detail = undefined}/>
    {:else}
      <div class="strip">
        <dl class="facts">
          <div class="hero"><dt>ORN/SOL</dt><dd>{latest ? price(latest.price) : '—'}</dd></div>
          <div><dt>{t('24h change')}</dt><dd class:up={(day.change ?? 0) > 0} class:down={(day.change ?? 0) < 0}>{day.change === null ? '—' : sign(day.change)}</dd></div>
          <div><dt>{t('24h high')}</dt><dd>{day.high !== null ? price(day.high) : '—'}</dd></div>
          <div><dt>{t('24h low')}</dt><dd>{day.low !== null ? price(day.low) : '—'}</dd></div>
          <div><dt>{t('24h volume')} <small>ORN</small></dt><dd>{latest ? ornText(day.orn, settings.language, 0) : '—'}</dd></div>
          <div><dt>{t('24h volume')} <small>{shownMoney.toUpperCase()}</small></dt><dd>{latest ? volumeIn(day.sol, shownMoney, session.rates, settings.language) : '—'}</dd></div>
        </dl>
        <div class="tools">
          <Dropdown variant="compact" label={t('Currency')} value={shownMoney} options={options}
            text={shownMoney === 'sol' ? 'SOL' : shownMoney.toUpperCase()} onchange={(value: Money) => session.setMoney(value)}/>
          {#if others}<button class="action" onclick={() => more = true}>{t('Other exchanges')}</button>{/if}
        </div>
      </div>
      <div class="trade {moved.map(line => 'own-' + line).join(' ')}" style={tracks}>
        <div class="left">
          <div class="upper">
            <div class="cell chart"><Chart {session}/></div>
            <Grip line="book" {session}/>
            <div class="cell book"><OrderBook {session} {fresh} {pick} own={() => tab = 'open'}/></div>
          </div>
          <Grip line="orders" {session}/>
          <div class="cell panel"><Orders {session} bind:tab open={id => detail = id} orn={snapshot.overview.balance} {sol}/></div>
        </div>
        <Grip line="side" {session}/>
        <div class="right">
          <div class="cell ticket"><Ticket bind:this={ticket} {session} orn={snapshot.overview.balance} {sol} own={snapshot.solanaAddress ?? null} done={made}
            {coins} {swap}/></div>
          <div class="cell trades"><Trades {session}/></div>
        </div>
      </div>
      {#if session.problem && !session.book}<p class="problem" role="alert">{engineText(session.problem, d)}</p>{/if}
    {/if}
  </main>
  {#if more && others}<Others client={others} close={() => more = false}/>{/if}
</div>

<style>
  .ex { --gx: clamp(18px, 2vw, 26px); height: 100%; display: grid; grid-template-rows: 50px minmax(0, 1fr); container-type: inline-size;
    font-size: 13px; font-variant-numeric: tabular-nums; }
  header, h1 { display: flex; align-items: center; gap: 9px; }
  header { border-bottom: 1px solid var(--stroke); padding: 0 20px 0 var(--traffic, 26px); color: var(--dim); }
  h1, strong, .root { flex: none; font-size: 13px; font-weight: 540; color: var(--ink); white-space: nowrap; }
  .root { color: var(--dim); }
  .root:hover { color: var(--ink); }
  .drag { flex: 1; align-self: stretch; }
  main { min-height: 0; margin-left: var(--inset, 0px); display: flex; flex-direction: column; overflow: hidden; }

  .strip { display: flex; align-items: stretch; flex: none; border-bottom: 1px solid var(--stroke); }
  .facts { flex: 1; min-width: 0; display: grid; grid-template-columns: 1.4fr repeat(5, minmax(0, 1fr)); margin: 0; padding: 14px 0 13px; }
  .facts div { padding-left: clamp(14px, 1.8vw, 30px); min-width: 0; }
  .facts div:first-child { padding-left: var(--gx); }
  .facts div + div { border-left: 1px solid var(--stroke); }
  dt { font-size: 12px; color: var(--dim); margin-bottom: 4px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  dd { margin: 0; font-size: clamp(15px, 1.25vw, 18px); font-weight: 505; line-height: 1.3; letter-spacing: -.03em; color: var(--ink); white-space: nowrap; }
  dt small { font-size: inherit; color: var(--quiet); }
  .hero dt { margin-bottom: 1px; font-size: clamp(15px, 1.3vw, 18px); line-height: 1.3; letter-spacing: -.02em; color: var(--ink); font-weight: 580; }
  .hero dd { font-size: clamp(17px, 1.45vw, 21px); letter-spacing: -.035em; }
  dd.up { color: var(--good); }
  dd.down { color: var(--danger, #e5675d); }
  .tools { flex: none; display: flex; align-items: center; gap: 10px; padding: 0 var(--gx) 0 clamp(14px, 1.8vw, 30px); border-left: 1px solid var(--stroke); }
  .tools .action { min-height: 30px; white-space: nowrap; }

  .trade { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 73fr) minmax(300px, 27fr); }
  /* The lines between the panels lie over these grids (Grip.svelte). */
  .trade, .left, .upper, .right { position: relative; }
  .left, .right { display: grid; min-height: 0; min-width: 0; }
  .left { grid-template-rows: minmax(0, 1fr) clamp(180px, 31%, 300px); border-right: 1px solid var(--stroke); }
  .upper { display: grid; grid-template-columns: minmax(0, 48fr) minmax(252px, 25fr); min-height: 0; min-width: 0; border-bottom: 1px solid var(--stroke); }
  /* The form always shows in full and the trades take the rest. In a short window they keep
     a few rows, and the column scrolls. */
  .right { grid-template-rows: max-content minmax(150px, 1fr); overflow-y: auto; }
  .cell { min-height: 0; min-width: 0; overflow: hidden; }
  /* Its table goes by the room it has, which the lines change. */
  .panel { container-type: inline-size; }
  .chart { border-right: 1px solid var(--stroke); }
  .ticket { overflow: visible; border-bottom: 1px solid var(--stroke); }
  .problem { margin: 0; padding: 12px var(--gx); color: var(--quiet); }

  @container (max-width: 1000px) {
    .facts { grid-template-columns: 1.15fr repeat(5, minmax(0, 1fr)); }
    .facts div { padding-left: 12px; }
    .facts div:first-child { padding-left: var(--gx); }
    dt { font-size: 11.5px; }
    .tools { gap: 6px; padding: 0 14px 0 12px; }
  }
  /* Narrower, the three columns stay side by side with a slimmer chart and ticket,
     so the order book is never pushed out of view below the fold. */
  @container (max-width: 1029px) {
    .trade { grid-template-columns: minmax(0, 1fr) 268px; }
    .upper { grid-template-columns: minmax(0, 1fr) 246px; }
  }
  /* Where the person dragged the lines (sizes.ts). */
  @container (min-width: 760.02px) {
    .own-side { grid-template-columns: minmax(0, 1fr) var(--side); }
    .own-book .upper { grid-template-columns: minmax(0, 1fr) var(--book); }
    .own-orders .left { grid-template-rows: minmax(0, 1fr) var(--orders); }
  }
  /* Narrower still: the chart takes the full width, with the order book and the ticket
     side by side right under it. */
  @container (max-width: 760px) {
    .facts div { padding-left: clamp(14px, 1.8vw, 30px); }
    main { overflow-y: auto; }
    .strip { flex-wrap: wrap; }
    .facts { flex-basis: 100%; grid-template-columns: repeat(3, minmax(0, 1fr)); row-gap: 14px; }
    .facts div:nth-child(4) { border-left: 0; padding-left: var(--gx); }
    .tools { flex-basis: 100%; padding: 10px var(--gx); border-left: 0; border-top: 1px solid var(--stroke); }
    .trade { flex: none; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
    .left, .right, .upper { display: contents; }
    .chart { order: 1; grid-column: 1 / -1; height: 300px; border-right: 0; border-bottom: 1px solid var(--stroke); }
    .book { order: 2; height: 440px; border-right: 1px solid var(--stroke); border-bottom: 1px solid var(--stroke); }
    .ticket { order: 3; height: 440px; overflow-y: auto; overscroll-behavior: contain; }
    .trades { order: 4; grid-column: 1 / -1; height: 380px; border-bottom: 1px solid var(--stroke); }
    .panel { order: 5; grid-column: 1 / -1; height: 340px; }
  }
  @container (max-width: 560px) {
    .trade { grid-template-columns: minmax(0, 1fr); }
    .book { order: 3; border-right: 0; }
    .ticket { order: 2; height: auto; border-bottom: 1px solid var(--stroke); }
  }
  @container (max-width: 480px) {
    .facts { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .facts div:nth-child(odd) { border-left: 0; padding-left: var(--gx); }
    .facts div:nth-child(even) { padding-left: clamp(14px, 4vw, 24px); border-left: 1px solid var(--stroke); }
  }
</style>
