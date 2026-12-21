<script lang="ts">
  import { onMount } from 'svelte';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { display } from '../../preferences.svelte.ts';
  import { catalog } from './catalog.svelte.ts';
  import { numbered, pieceName, posterUrl, toOrn, type Collection } from './collections.ts';
  import { saleHistory, volume, type Sale } from './activity.ts';
  import PriceChart from './PriceChart.svelte';

  let { id, collection, open, piece, floor, count }: {
    id: string; collection?: Collection; open?: (n: number) => void; piece?: number;
    floor?: number | null; count?: number;
  } = $props();
  const { t, settings } = display();
  let history = $state.raw<Sale[]>();
  let error = $state(false);
  let limit = $state(25);
  let days = $state(0);
  let now = $state(Date.now());
  const date = $derived(new Intl.DateTimeFormat(settings.language, { dateStyle:'medium', timeStyle:'short' }));
  const visible = $derived((history ?? []).filter(s => (!piece || piece === s.n) && (!days || s.at >= (now + catalog.offset) / 1000 - days * 86400)));
  const high = $derived(history?.reduce((max, s) => Math.max(max, Number(s.units)), 0));

  async function refresh() {
    if (document.hidden) return;
    error = false;
    try {
      history = await saleHistory(id);
      now = Date.now();
    } catch { error = true; }
  }
  onMount(() => {
    void refresh();
    const timer = setInterval(refresh, 60_000);
    document.addEventListener('visibilitychange', refresh);
    return () => { clearInterval(timer); document.removeEventListener('visibilitychange', refresh); };
  });
</script>

<div class="sales">
  {#if error}
    <div class="retry" role="alert">{t('Couldn’t load sale history.')} <button class="action" onclick={refresh}>{t('Try again')}</button></div>
  {/if}
  {#if history}
    {#if collection && open}
      <dl>
        <div><dt>{t('Floor price')}</dt><dd>{floor ? toOrn(floor) : '—'}{#if floor}<small>ORN</small>{/if}</dd></div>
        <div><dt>{t('Total volume')}</dt><dd>{volume(history)}<small>ORN</small></dd></div>
        <div><dt>{t('Highest sale')}</dt><dd>{high ? toOrn(high) : '—'}{#if high}<small>ORN</small>{/if}</dd></div>
        <div><dt>{t('Unique holders')}</dt><dd>{count ?? '—'}</dd></div>
      </dl>
      <div class="heading">
        <h3>{t('Sale history')} <span>{visible.length}</span></h3>
        <div class="ranges">
          {#each [1,7,30,0] as d}
            <button aria-pressed={days === d} onclick={() => { days = d; limit = 25; }}>{d === 0 ? t('All time') : d === 1 ? '24H' : d + 'D'}</button>
          {/each}
        </div>
      </div>
      {#if visible.length}
        <PriceChart sales={visible} {collection} {date} {open} {days} now={(now + catalog.offset)/1000}/>
      {/if}
    {/if}
    {#if visible.length}
      <ol>
        {#each visible.slice(0,limit) as sale}
          {#snippet trade()}
            <span class="parties">{sale.seller ?? '—'} <ArrowRight size={13}/> {sale.buyer ?? '—'}</span>
            <time datetime={new Date(sale.at * 1000).toISOString()}>{date.format(sale.at * 1000)}</time>
            <strong>{toOrn(sale.units)}<small>ORN</small></strong>
          {/snippet}
          <li>
            {#if collection && open}
              <button class="sale" onclick={() => open?.(sale.n)}>
                <img loading="lazy" src={posterUrl(id,sale.n,false)} alt=""/>
                <b>{pieceName(collection, sale.n)} <span>#{numbered(sale.n)}</span></b>
                {@render trade()}
              </button>
            {:else}
              <div class="sale single">{@render trade()}</div>
            {/if}
          </li>
        {/each}
      </ol>
      {#if visible.length > limit}<button class="action more" onclick={() => limit += 25}>{t('Show more')}</button>{/if}
    {:else}
      <p>{days ? t('No sales in this period.') : t('No sales yet')}</p>
    {/if}
  {:else if !error}
    <p role="status">{t('Loading…')}</p>
  {/if}
</div>

<style>
  .sales { display:grid; gap:18px; grid-template-columns:minmax(0,1fr); font-variant-numeric:tabular-nums; }
  dl { display:grid; grid-template-columns:repeat(4,1fr); margin:0; padding:18px 0; border:1px solid var(--stroke); background:var(--panel); border-radius:15px; }
  dl div { padding:0 clamp(12px,2cqi,24px); min-width:0; overflow-wrap:anywhere; }
  dl div+div { border-left:1px solid var(--stroke); }
  dt, small, time, p, b span, h3 span { font-size:13px; color:var(--dim); font-weight:450; }
  small { margin-inline-start:4px; }
  dd { margin:5px 0 0; font-size:clamp(19px,2.2cqi,26px); letter-spacing:-.02em; font-weight:610; }
  .heading,.retry { display:flex; flex-wrap:wrap; align-items:center; gap:10px; justify-content:space-between; }
  h3 { margin:0; font-size:17px; font-weight:600; }
  h3 span { margin-left:4px; }
  button:not(.action) { background:none; border:0; cursor:pointer; color:inherit; font:inherit; }
  .ranges { display:flex; border:1px solid var(--stroke); padding:3px; border-radius:10px; gap:2px; }
  .ranges button { font-size:13px; padding:6px 11px; color:var(--dim); border-radius:7px; font-weight:550; }
  .ranges button[aria-pressed="true"] { background:var(--ink); color:var(--ground, var(--background)); }
  .ranges button[aria-pressed="false"]:hover { color:var(--ink); }
  ol { padding:0; margin:0; list-style:none; }
  li+li { border-top:1px solid var(--stroke); }
  .sale { display:grid; grid-template-columns:76px 1fr 1.3fr 1fr minmax(90px,.6fr); gap:14px; align-items:center; text-align:start; width:100%; padding:12px 6px; font-size:14px; overflow-wrap:anywhere; }
  button.sale:hover { background:var(--surface-hover); border-radius:9px; }
  img { width:100%; aspect-ratio:16/9; object-fit:cover; border-radius:7px; }
  b,strong { font-weight:590; }
  b span { margin-left:3px; font-size:12px; }
  strong { justify-self:end; }
  .parties { display:flex; min-width:0; gap:7px; align-items:center; font-size:13px; }
  .parties :global(svg) { flex:none; color:var(--dim); }
  .single { grid-template-columns:1fr auto; gap:5px; padding-inline:0; }
  .single strong { grid-area:1/2/3; max-width:115px; }
  .single time { grid-column:1; }
  .more { justify-self:center; border:1px solid var(--stroke); }
  p { text-align:center; margin:30px 0; }
  @container cbx (max-width:830px) {
    button.sale { grid-template-columns:74px 1fr auto; gap:4px 11px; }
    img { grid-row:1/4; }
    .parties, time { grid-column:2; }
    button.sale strong { grid-area:1/3/4; }
    time { font-size:12px; }
  }
  @container cbx (max-width:590px) {
    dl { grid-template-columns:repeat(2,1fr); row-gap:17px; padding:14px 0; }
    dl div:nth-child(3) { border:0; }
    .ranges button { padding:7px 8px; }
    button.sale { grid-template-columns:55px 1fr minmax(55px,auto); padding-inline:0; column-gap:8px; }
    img { aspect-ratio:1; }
    .parties { flex-wrap:wrap; gap:3px; font-size:12px; }
    strong { max-width:84px; text-align:right; }
  }
</style>
