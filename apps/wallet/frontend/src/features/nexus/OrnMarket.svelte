<script lang="ts">
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import { bookRows, bookUnit, DAY, dayStats, offerSales, ornText, priceIn } from '../../services/market.ts';
  import type { WalletControls } from '../../services/wallet.ts';
  import type { Destination } from '../home/panels.ts';
  import type { MarketView } from './Nexus.svelte';
  import type { NexusSession } from './session.svelte.ts';
  import Spark from './Spark.svelte';

  let { session, exchange, exchanges, now, full, open, mobile }: {
    session: NexusSession; exchange?: MarketView; exchanges?: WalletControls['exchanges'];
    mobile?: boolean; now: number; full: boolean; open: (d:Destination) => void;
  } = $props();
  const external = $derived(session.source === 'xendris');
  const summary = $derived(session.feeds.xendris);
  const history = $derived(session.feeds.xendris_trades);
  const usdt = new Intl.NumberFormat(undefined, { maximumSignificantDigits: 9 });
  const stamp = (ms:number) => new Date(ms).toLocaleString(undefined, {
    month:'short', day:'numeric', hour:'numeric', minute:'2-digit',
  });

  // Derive each view from one venue. A missing USDT quote cannot fall
  // through to a SOL price, or mix trades between the two markets.
  const market = $derived.by(() => {
    if (external) {
      const q = summary?.data;
      const trades = history?.data ?? [];
      return {
        last: q ? usdt.format(q.last) : null, unit:'USDT', change:q?.change,
        bid:q?.bid, ask:q?.ask, volume:q?.volume, trades,
        prices:trades.map(t => t.price).reverse(),
      };
    }
    const trades = exchange?.trades ?? [];
    const recent = trades.filter(t => t.at > now / 1000 - DAY);
    const day = dayStats(trades, now / 1000);
    const book = exchange && bookRows(exchange.book?.offers ?? [],
      exchange.offersKnown ? offerSales(exchange.offers) : exchange.sales);
    return {
      last: trades[0] && exchange ? priceIn(trades[0].price, exchange.money, exchange.rates) : null,
      unit:'per ORN', change:day.change, bid:book?.bids[0]?.price ?? exchange?.bestBid, ask:book?.asks[0]?.price,
      volume: trades.length ? day.orn : null, prices:recent.map(t => t.price).reverse(),
      trades:trades.slice(0,30).map(t => ({ time:t.at*1000, price:t.price, orn:t.orn })),
    };
  });
  const price = (value?: number | null) => !value ? '—' :
    external ? usdt.format(value) + ' USDT' : bookUnit(value) + ' SOL';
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
    <strong>{market.last}</strong><small>{market.unit}</small>
    {#if market.change != null}
      <span class:loss={market.change < 0} class:gain={market.change >= 0}>
        {market.change > 0 ? '+' : ''}{market.change.toFixed(2)}% · 24h
      </span>
    {/if}
  </div>
  <Spark tall values={market.prices}/>
  {#if oldQuote}
    <small class="stamp">Last Xendris quote · {stamp(summary!.at*1000)}</small>
  {:else if market.trades[0] && (full || market.prices.length < 2)}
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
  .lead span { margin-left:auto; font-size:12px; font-weight:520; }
  .line.trade { display:grid; grid-template-columns:repeat(3,1fr); text-align:right; }
  .trade small { text-align:left; }
</style>
