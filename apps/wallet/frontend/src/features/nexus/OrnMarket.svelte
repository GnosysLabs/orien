<script lang="ts">
  import { untrack } from 'svelte';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import { bookRows, dayStats, isFrame, offerSales, ornText, perDollar, priceIn, worthMoney, type Frame, type Rates } from '../../services/market.ts';
  import type { WalletControls } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import Chart from '../exchange/Chart.svelte';
  import type { Destination } from '../home/panels.ts';
  import type { MarketView } from './Nexus.svelte';
  import type { NexusSession } from './session.svelte.ts';

  let { session, exchange, exchanges, now, full, open, mobile }: {
    session: NexusSession; exchange?: MarketView; exchanges?: WalletControls['exchanges'];
    mobile?: boolean; now: number; full: boolean; open: (d:Destination) => void;
  } = $props();
  const external = $derived(session.source === 'xendris');
  const summary = $derived(session.feeds.xendris);
  const history = $derived(session.feeds.xendris_trades);
  const { settings } = display();
  // Every price is told in the person's currency, or in dollars when the Exchange shows SOL.
  // Xendris trades in USDT, counted as a dollar each: its rates are per dollar, not per SOL.
  const chosen = $derived(exchange?.money ?? 'usd');
  const dollar = $derived(perDollar(chosen, exchange?.rates ?? {}));
  const money = $derived(external ? dollar.code : worthMoney(chosen, exchange?.rates ?? {}));
  const rates = $derived<Rates>(external ? { [dollar.code]: dollar.rate } : exchange?.rates ?? {});
  let frame = $state<Frame>(untrack(() => {
    const kept = session.local<unknown>('chart', '1h');
    return isFrame(kept) ? kept : '1h';
  }));
  function setFrame(next: Frame) { frame = next; session.store('chart', next); }
  const stamp = (ms:number) => new Date(ms).toLocaleString(undefined, {
    month:'short', day:'numeric', hour:'numeric', minute:'2-digit',
  });

  // Derive each view from one venue. A missing Xendris quote cannot fall
  // through to an ORIEN price, or mix trades between the two markets.
  const market = $derived.by(() => {
    if (external) {
      const q = summary?.data;
      const trades = history?.data ?? [];
      return {
        last:q?.last, change:q?.change,
        bid:q?.bid, ask:q?.ask, volume:q?.volume, trades,
        // Oldest first: of trades made at one moment, the last one closes the candle.
        chart:trades.map(t => ({ at:t.time/1000, orn:t.orn, sol:t.price*t.orn, price:t.price })).reverse(),
      };
    }
    const trades = exchange?.trades ?? [];
    const day = dayStats(trades, now / 1000);
    const book = exchange && bookRows(exchange.book?.offers ?? [],
      exchange.offersKnown ? offerSales(exchange.offers) : exchange.sales);
    return {
      last:trades[0]?.price, change:day.change, bid:book?.bids[0]?.price ?? exchange?.bestBid, ask:book?.asks[0]?.price,
      volume: trades.length ? day.orn : null, chart:trades,
      trades:trades.slice(0,30).map(t => ({ time:t.at*1000, price:t.price, orn:t.orn })),
    };
  });
  const price = (value?: number | null) => value ? priceIn(value, money, rates, settings.language) : '—';
  const oldQuote = $derived(external && summary?.data && (session.offline ||
    (summary.stale && !summary.loading) || now - summary.at*1000 > 60000));
  const oldTrades = $derived(external && history?.data && (session.offline ||
    (history.stale && !history.loading) || now - history.at*1000 > 60000));
  let opening = $state(false);
  let failed = $state(false);
  async function visitXendris() {
    if (!exchanges || opening) return;
    opening = true;
    failed = false;
    try {
      // The wallet's signed exchange list supplies the destination.
      const list = await exchanges.list();
      if (!list.some(item => item.id === 'xendris' && item.pairs[0]?.pair === 'ORN/USDT')) throw new Error();
      await exchanges.open('xendris');
    } catch { failed = true; }
    finally { opening = false; }
  }
</script>

{#if market.last}
  <div class="lead">
    <strong>{price(market.last)}</strong><small>per ORN</small>
    {#if market.change != null}
      <span class:loss={market.change < 0} class:gain={market.change >= 0}>
        {market.change > 0 ? '+' : ''}{market.change.toFixed(2)}% · 24h
      </span>
    {/if}
  </div>
  {#if market.chart.length}
    <div class="chart" class:full>
      {#key external}
        <Chart inline share={full && !external} label={external ? 'ORN / USDT price chart' : undefined}
          session={{ trades:market.chart, frame, setFrame, money, rates }}/>
      {/key}
    </div>
  {/if}
  {#if oldQuote}
    <small class="stamp">Last Xendris quote · {stamp(summary!.at*1000)}</small>
  {:else if market.trades[0] && full}
    <small class="stamp">Last trade · {stamp(market.trades[0].time)}</small>
  {/if}
{:else if external}
  <p>{summary?.loading || (!summary && session.checking) ? 'Updating Xendris…' : 'Xendris price unavailable'}</p>
{:else}
  <p>{exchange?.loading ? 'Reading the exchange…' : 'No recent trades available'}</p>
{/if}
{#if oldTrades}<small class="stamp">Trades updated · {stamp(history!.at*1000)}</small>{/if}
<div class="facts quotes">
  <div><small>Best bid</small><b>{price(market.bid)}</b></div>
  <div><small>Best ask</small><b>{price(market.ask)}</b></div>
  <div><small>24h volume</small><b>{market.volume != null ? ornText(market.volume) + ' ORN' : '—'}</b></div>
</div>
{#if !external && exchange?.problem}<small>Exchange data may be out of date</small>{/if}
{#if full}
  <div class="line">
    <b>Latest trades · {external ? 'ORN/USDT' : 'ORN/SOL'}</b>
    {#if external}
      {#if exchanges}<button class="action" disabled={opening} onclick={visitXendris}>Open Xendris <ExternalLink size={14}/></button>{/if}
    {:else if !mobile}<button class="action" onclick={() => open('Exchange')}>Open Exchange</button>{/if}
  </div>
  {#if external && failed}<p role="alert">Couldn’t open Xendris. Try again in a moment.</p>{/if}
  {#each market.trades.slice(0,30) as trade}
    <div class="line trade">
      <small>{stamp(trade.time)}</small><span>{ornText(trade.orn,undefined,6)} ORN</span><b>{price(trade.price)}</b>
    </div>
  {:else}
    <p>{external && history?.loading ? 'Loading trades…' : external && !history?.data ? 'Xendris trades unavailable' : 'No recent trades'}</p>
  {/each}
{/if}

<style>
  .stamp { display:block; margin-block:6px 14px; }
  /* The Exchange's chart, edge to edge, above the tile's own button so its candles can be pointed at. */
  .chart {
    --gx:var(--pad); position:relative; z-index:2; flex:1 0 190px; min-height:190px;
    margin:10px calc(-1 * var(--pad)) 12px; border-block:1px solid var(--divider);
  }
  .chart.full { flex:none; height:clamp(280px, 46vh, 460px); }
  .chart > :global(section) { position:absolute; inset:0; }
  .lead span { margin-left:auto; font-size:12px; font-weight:520; }
  .line.trade { display:grid; grid-template-columns:repeat(3,1fr); text-align:right; }
  .trade small { text-align:left; }
</style>
