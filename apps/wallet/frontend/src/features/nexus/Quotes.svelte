<script lang="ts">
  import { untrack } from 'svelte';
  import { fresh, type Coin } from './board.ts';
  import type { NexusSession } from './session.svelte.ts';
  import type { Rates } from '../../services/market.ts';
  import Swap from '@lucide/svelte/icons/arrow-left-right';
  let {
    session,
    kind,
    full,
    rates,
    now,
  }: { session: NexusSession; kind: 'heatmap' | 'converter'; full: boolean; rates: Rates; now: number } = $props();
  const markets = $derived(session.feeds.markets);
  const coins = $derived(markets?.data?.coins.filter((c) => c.price > 0) ?? []);
  let period = $state<'hour' | 'day' | 'week'>('day');
  let focus = $state<number>();
  const selected = $derived(coins.find((c) => c.id === focus));
  type Box = { coin: Coin; x: number; y: number; w: number; h: number };
  function divide(rows: Coin[], x = 0, y = 0, w = 100, h = 100): Box[] {
    if (rows.length <= 1) return rows.length ? [{ coin: rows[0]!, x, y, w, h }] : [];
    const cap = rows.reduce((a, b) => a + b.cap!, 0);
    let n = 0,
      sum = 0;
    while (n < rows.length - 1 && sum < cap / 2) sum += rows[n++]!.cap!;
    const f = sum / cap;
    return w * (full ? 1.6 : 1.9) > h
      ? [...divide(rows.slice(0, n), x, y, w * f, h), ...divide(rows.slice(n), x + w * f, y, w * (1 - f), h)]
      : [...divide(rows.slice(0, n), x, y, w, h * f), ...divide(rows.slice(n), x, y + h * f, w, h * (1 - f))];
  }
  const percent = (n: number | null) => (n == null ? '—' : (n > 0 ? '+' : '') + n.toFixed(2) + '%');
  const orn = $derived((session.feeds.xendris?.data?.last ?? 0) * (coins.find((c) => c.symbol === 'USDT')?.price ?? 0));
  const units = $derived([
    { key: 'usd', label: 'USD', price: 1 },
    ...Object.entries(rates).flatMap(([k, v]) =>
      k !== 'usd' && rates.usd && v > 0 ? [{ key: k, label: k.toUpperCase(), price: rates.usd / v }] : []
    ),
    ...(orn > 0 ? [{ key: 'orn', label: 'ORN · ORIEN', price: orn }] : []),
    ...coins.map((c) => ({ key: String(c.id), label: c.symbol + ' · ' + c.name, price: c.price })),
  ]);
  let [from, to] = $state(untrack(() => session.local('pair', ['90', 'usd']) as [string, string]));
  let amount = $state<number | undefined>(1);
  const base = $derived(units.find((u) => u.key === from));
  const quote = $derived(units.find((u) => u.key === to));
  const result = $derived(base && quote && amount != null ? (amount * base.price) / quote.price : NaN);
  const format = (n: number) => n.toLocaleString(undefined, { maximumSignificantDigits: 8 });
  function swap() {
    [from, to] = [to, from];
    session.store('pair', [from, to]);
  }
</script>

{#if !coins.length}
  <p>{session.checking?'Loading prices…':'Prices unavailable'}</p>
{:else if kind==='heatmap'}
  {#if full}
    <div class="tools">
      {#each ['hour','day','week'] as p,i}
        <button class:chosen={p===period} onclick={()=>period=p as typeof period}>{['1 hour','24 hours','7 days'][i]}</button>
      {/each}
      <small>Area by market cap</small>
    </div>
  {/if}
  <div class="map" class:full>
    {#each divide(coins.filter(c=>c.cap && c.cap>0).slice(0,full?50:12)) as box}
      {@const c=box.coin}
      {@const n=c[period]}
      <button style:left={box.x+'%'} style:top={box.y+'%'} style:width={box.w+'%'} style:height={box.h+'%'}
        style:background={!n?'#39425b':'color-mix(in srgb,'+(n<0?'#bb3f52':'#078059')+' '+Math.min(100,42+Math.abs(n)*7)+'%, #19202c)'}
        disabled={!full} title={c.name+' '+percent(n)} aria-label={c.name+' '+percent(n)} onclick={()=>focus=c.id}>
        <span>{c.symbol}</span><span>{percent(n)}</span>
      </button>
    {/each}
  </div>
  {#if full}
    {#if selected}<div class="line"><b>{selected.name}</b>{format(selected.price)} USD <span>{percent(selected[period])}</span></div>{/if}
    {#each coins.slice(0,50) as c}
      <button class="line" onclick={()=>focus=c.id}><b>{c.symbol}</b><small>{format(c.price)} USD</small><span class:gain={(c[period]??0)>0} class:loss={(c[period]??0)<0}>{percent(c[period])}</span></button>
    {/each}
  {:else}<small>24 hours · Sized by market cap</small>{/if}
{:else}
  <div class="convert">
    {#if full}
      <label>Amount<input class="nx-field" type="number" min="0" step="any" bind:value={amount}/></label>
      <div class="line">
        <select class="nx-field" aria-label="From" bind:value={from} onchange={e=>session.store('pair',[e.currentTarget.value,to])}>
          {#each units as u}<option value={u.key}>{u.label}</option>{/each}
        </select>
        <button class="action" aria-label="Swap currencies" onclick={swap}><Swap size={16}/></button>
        <select class="nx-field" aria-label="To" bind:value={to} onchange={e=>session.store('pair',[from,e.currentTarget.value])}>
          {#each units as u}<option value={u.key}>{u.label}</option>{/each}
        </select>
      </div>
    {:else}<p>1 {base?.label??'—'} ≈</p>{/if}
    {#if Number.isFinite(result) && result>=0}
      <div class="lead"><strong>{format(result)}</strong><small>{quote?.label.split(' ')[0]}</small></div>
      {#if from==='orn' || to==='orn'}
        <small>ORN/USDT · Xendris · USD estimate via CoinLore</small>
        {#if session.feeds.xendris?.stale}<p>Using the last available ORN quote</p>{/if}
      {:else}<small>Indicative price · CoinLore</small>{/if}
    {:else}<p>Choose available currencies and a valid amount.</p>{/if}
  </div>
{/if}
{#if markets?.data && !fresh(markets,now)}<p>Last prices · {new Date(markets.data.synced).toLocaleString()}</p>{/if}

<style>
  .map{position:relative;height:162px;border-radius:10px;overflow:hidden;margin:0 0 10px}
  .map.full{height:clamp(300px,45vh,510px);margin-top:18px}
  .map button{container-type:size;position:absolute;border:1px solid var(--background);border-radius:4px;display:grid;place-content:center;overflow:hidden;gap:3px;color:white;padding:0}
  .map button:disabled{opacity:1;pointer-events:none}
  .map button:focus-visible,.map button:enabled:hover{border-color:white}
  .map span{font-size:clamp(10px,15cqi,18px);font-weight:600}
  .map span+span{font-weight:440;font-size:clamp(10px,12cqi,14px)}
  @container (width < 36px) or (height < 19px){.map span{display:none}}
  @container (width < 60px) or (height < 44px){.map span+span{display:none}}
  .convert{max-width:560px;overflow-wrap:anywhere}
  label{display:grid;gap:8px;color:var(--dim)}
</style>
