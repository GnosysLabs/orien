<script lang="ts">
  import Dropdown from '../../components/Dropdown.svelte';
  import Mark from '../../components/Mark.svelte';
  import Search from '@lucide/svelte/icons/search';
  import Star from '@lucide/svelte/icons/star';
  import Bell from '@lucide/svelte/icons/bell';
  import X from '@lucide/svelte/icons/x';
  import { money, type Rates, type Money } from '../../services/market.ts';
  import { fresh, type Coin } from './board.ts';
  import type { NexusSession } from './session.svelte.ts';
  import Spark from './Spark.svelte';

  let { mobile = false, session, kind, full, now, rates, currency, go }: {
    mobile?:boolean; session: NexusSession; kind: 'watch' | 'top' | 'alerts'; full: boolean; now: number;
    rates: Rates; currency: Money; go: (kind: 'watch' | 'top' | 'alerts') => void;
  } = $props();
  const board = $derived(session.board);
  const market = $derived(session.feeds.markets);
  const coins = $derived(market?.data?.coins ?? []);
  const live = $derived(fresh(market, now) && !session.offline);
  const fiat = $derived(currency !== 'sol' && rates.usd && rates[currency] ? currency : 'usd');
  const factor = $derived(fiat === 'usd' ? 1 : rates[fiat]! / rates.usd!);
  const compact = $derived(new Intl.NumberFormat(undefined, { style:'currency', currency:fiat, notation:'compact', maximumFractionDigits:1 }));
  // Key by provider ID. Different assets can share a ticker.
  const marks = {
    90: ['bitcoin','#f29526'], 80: ['ethereum','#637be3'], 48543: ['SOL','#8163d5'],
    518: ['usdt','#25987d'], 33285: ['USDC','#2a73ba'], 2710: ['binance-smart-chain','#c5911c'],
    44883: ['avalanche','#dd4545'],
  } as const;
  const columns = ['rank','hour','day','week','cap','volume','price'] as const;
  type Column = typeof columns[number];
  let sort = $state<Column>();
  let reverse = $state(false);
  let query = $state('');
  let selected = $state<number>();
  let amount = $state<number>();
  let direction = $state('above');
  const target = $derived(coins.find(c => c.id === selected));
  const starred = $derived(board.stars.map(id => coins.find(c => c.id === id)).filter((c): c is Coin => !!c));
  const rows = $derived.by(() => {
    const list = (kind === 'watch' ? starred : coins).filter(c => (c.name + ' ' + c.symbol).toLowerCase().includes(query.toLowerCase().trim()));
    const key = sort;
    if (key) list.sort((a,b) => ((a[key] ?? -Infinity) - (b[key] ?? -Infinity)) * (reverse ? -1 : 1));
    return full ? list : list.slice(0,5);
  });
  function toggle(id: number) {
    if (board.stars.length >= 100 && !board.stars.includes(id)) return;
    session.update({ stars: board.stars.includes(id) ? board.stars.filter(i => i !== id) : [...board.stars, id] });
  }
  function choose(c: Coin) {
    selected = c.id;
    amount = undefined;
    direction = 'above';
  }
  const above = $derived(direction === 'above');
  const valid = $derived(live && board.alerts.length < 3 && target && amount && Number.isFinite(amount)
    && amount > 0 && (above ? amount > target.price : amount < target.price));
  function create() {
    if (!valid || !target || !amount) return;
    session.update({ alerts:[...board.alerts, { coin:target.id, above, usd:amount, fired:false }] });
    selected = undefined;
    go('alerts');
  }
  function order(key: Column) {
    reverse = sort === key ? !reverse : key !== 'rank';
    sort = key;
  }
  const names = { rank:'#', price:'Price', hour:'1h', day:'24h', week:'7d', cap:'Market cap', volume:'Volume' };
</script>
{#snippet change(value: number | null)}
  <span class:gain={value !== null && value > 0} class:loss={value !== null && value < 0}>
    {value === null ? '—' : (value > 0 ? '+' : '') + value.toFixed(2) + '%'}
  </span>
{/snippet}
{#snippet heading(key: Column)}
  <button onclick={() => order(key)}>{names[key]}{sort === key ? reverse ? ' ↓' : ' ↑' : ''}</button>
{/snippet}
{#if full}
  <div class="facts">
    <div><small>Watchlist</small><b>{board.stars.length} coins</b></div>
    <div><small>Price alerts</small><b>{board.alerts.length} of 3</b></div>
    <div><small>Currency</small><b>{fiat.toUpperCase()}</b></div>
    <div><small>Last quote</small><b>{market?.data ? new Date(market.data.synced).toLocaleTimeString() : '—'}</b></div>
  </div>
  <div class="tools">
    {#each ['watch','top','alerts'] as tab}
      <button aria-pressed={kind === tab} class:chosen={kind === tab} onclick={() => go(tab as typeof kind)}>{tab === 'watch' ? 'Watchlist' : tab === 'top' ? 'Top coins' : 'Price alerts'}</button>
    {/each}
    {#if kind !== 'alerts'}<label class="search"><Search size={15}/><input type="search" placeholder="Search coins" aria-label="Search coins" bind:value={query}/></label>{/if}
  </div>
{/if}
{#if kind === 'alerts'}
  {#each board.alerts as a, i}
    <div class="line">
      <b>{coins.find(c => c.id === a.coin)?.symbol ?? 'Coin #' + a.coin}</b>
      <span>{a.above ? 'Above' : 'Below'} ${a.usd}</span>
      <small class:gain={a.fired}>{a.fired ? 'Reached' : !live || !coins.some(c => c.id === a.coin) ? 'Paused' : 'Watching'}</small>
      {#if full}<button class="icon" aria-label="Delete alert" onclick={() => session.update({ alerts:board.alerts.filter((_,n) => i !== n) })}><X size={15}/></button>{/if}
    </div>
  {:else}<p>Use the bell beside a coin to set your first price alert.</p>{/each}
  {#if full}
    <p>Alerts use USD prices and run {mobile ? 'while Nexus is open on this phone' : 'while this wallet is unlocked with privacy mode off'}. Each alert fires once. Only the current top 100 coins are tracked.</p>
    <button class="action" onclick={() => go('top')}>Browse coins</button>
  {/if}
{:else}
  {#if target && full}
    <form class="tools" onsubmit={e => { e.preventDefault(); create(); }}>
      <b>{target.symbol} · {money(target.price,'usd')}</b>
      {#if board.alerts.length >= 3}
        <button class="chosen" onclick={() => go('alerts')} type="button">Manage your 3 alerts</button>
      {:else}
        <Dropdown label="Direction" value={direction} onchange={value => direction = value}
          options={[{ value: 'above', label: 'Above' }, { value: 'below', label: 'Below' }]}/>
        <input type="number" min="0" step="any" placeholder="Price in USD" aria-label="Price in USD" bind:value={amount}/>
        <button class="action primary" disabled={!valid}>Set alert</button>
      {/if}
      <button type="button" class="icon" aria-label="Cancel alert" onclick={() => selected = undefined}><X size={15}/></button>
    </form>
  {/if}
  {#if rows.length}
    <div class="table" class:full class:compact={mobile && full}>
      <div class="row labels">
        {#if full && !mobile}{@render heading('rank')}{/if}
        <span>Coin</span>
        {#if full && mobile}{@render heading('price')}{@render heading('day')}
        {:else if full}{@render heading('price')}{@render heading('hour')}{@render heading('day')}{@render heading('week')}{@render heading('cap')}{@render heading('volume')}{/if}
        {#if !full || !mobile}<span>7 days</span>{/if}
        {#if full}<span></span><span></span>{:else}<span>Price</span><span>24h</span>{/if}
      </div>
      {#each rows as c (c.id)}
        {@const mark = marks[c.id as keyof typeof marks]}
        <div class="row">
          {#if full && !mobile}<small>{c.rank}</small>{/if}
          <div class="coin">
            {#if mark}
              <i style:background={mark[1]} style:color="white"><Mark unit={mark[0]} size={13}/></i>
            {:else}<i style:--hue={(c.id * 137) % 360}>{c.symbol[0]}</i>{/if}
            <div><strong>{c.symbol}</strong>{#if c.name !== c.symbol}<small class="name">{c.name}</small>{/if}
              {#if full}{#each board.alerts.filter(a => a.coin === c.id) as a}<small class="alert">{a.above ? '↑' : '↓'} ${a.usd}{a.fired ? ' ✓' : ''}</small>{/each}{/if}
            </div>
          </div>
          {#if full}
            <span>{money(c.price * factor,fiat)}</span>
            {#if mobile}{@render change(c.day)}
            {:else}
              {@render change(c.hour)}{@render change(c.day)}{@render change(c.week)}
              <span>{c.cap === null ? '—' : compact.format(c.cap * factor)}</span>
              <span>{c.volume === null ? '—' : compact.format(c.volume * factor)}</span>
            {/if}
          {/if}
          {#if !full || !mobile}<Spark values={c.line ? [...c.line,c.price] : []}/>{/if}
          {#if full}
            <button class="icon" disabled={board.stars.length >= 100 && !board.stars.includes(c.id)} title="Watchlist" aria-label={'Star ' + c.symbol} aria-pressed={board.stars.includes(c.id)} onclick={() => toggle(c.id)}><Star size={15} fill={board.stars.includes(c.id) ? 'currentColor' : 'none'}/></button>
            <button class="icon" title="Set price alert" aria-label={'Alert for ' + c.symbol} onclick={() => choose(c)}><Bell size={15}/></button>
          {:else}
            <span>{money(c.price * factor,fiat)}</span>{@render change(c.day)}
          {/if}
        </div>
      {/each}
    </div>
  {:else if coins.length}<p>{query ? 'No matching coins.' : 'Star coins in Top coins to add them here.'}</p>
  {:else}<p>{market?.loading || (!market && session.checking) ? 'Updating prices…' : 'Coin prices unavailable'}</p>{/if}
  {#if kind === 'watch' && full && coins.length}
    {#each board.stars.filter(id => !coins.some(c => c.id === id)) as id}
      <div class="line">Coin #{id} · unavailable <button class="action" onclick={() => toggle(id)}>Remove</button></div>
    {/each}
  {/if}
{/if}
{#if market?.data && !live}<small>Last prices · {new Date(market.data.synced).toLocaleString()}</small>{/if}
<style>
  .table { overflow:auto; }
  .row { display:grid; grid-template-columns:minmax(72px,1.6fr) 1fr minmax(72px,1.25fr) 60px; gap:9px; align-items:center; min-height:32px; font-size:12px; text-align:right; }
  .row + .row { border-top:1px solid var(--nx-rule); }
  .row:not(.labels) { min-height:35px; }
  .row > span { white-space:nowrap; }
  .table:not(.full) .labels span:nth-child(2) { text-align:center; }
  @container tracker (max-width: 360px) {
    .table:not(.full) .name { display:none; }
    .table:not(.full) .row { gap:6px; grid-template-columns:minmax(62px,1fr) minmax(36px,.9fr) minmax(78px,1.1fr) 56px; }
  }
  .table.full .row { min-width:775px; grid-template-columns:27px minmax(125px,2fr) 1.3fr 1fr 1fr 1fr 1.25fr 1.2fr 1fr 28px 28px; min-height:49px; }
  .table.full.compact .row { min-width:0; grid-template-columns:minmax(0,1fr) auto 56px 44px 44px; gap:0; }
  .table.compact .coin .name { display:block; margin:0; overflow:hidden; text-overflow:ellipsis; }
  .table.compact .row > button.icon { width:44px; height:44px; }
  .table.compact .labels button { min-height:40px; }
  .coin { display:flex; align-items:center; gap:7px; min-width:0; text-align:left; }
  .coin div { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  i { display:grid; place-items:center; flex:none; border-radius:50%; width:20px; height:20px; font:600 11px system-ui; background:hsl(var(--hue) 55% 73%); color:#19191d; }
  .labels, .table.full .labels { min-height:25px; font-size:11px; color:var(--dim); }
  .labels span:first-of-type { text-align:left; }
  .labels button { text-align:right; }
  .name { margin-left: 5px; }
  .alert { display:block; }
  [aria-pressed=true] { color:#e9b45d; }
</style>
