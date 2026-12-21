<script lang="ts">
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import { display } from '../../preferences.svelte.ts';
  import { numbered, pieceName, toOrn, type Collection } from './collections.ts';
  import type { Sale } from './activity.ts';

  let { sales, collection, days, now, date, open }: {
    sales: Sale[]; collection: Collection; days: number; now: number;
    date: Intl.DateTimeFormat; open: (n: number) => void;
  } = $props();
  const { t, settings } = display();
  const end = $derived(days ? Math.max(now, sales[0]!.at) : sales[0]!.at);
  const start = $derived(days ? end - days*86400 : sales[sales.length-1]!.at);
  const short = $derived(new Intl.DateTimeFormat(settings.language, {
    month:'short', day:'numeric', ...(end-start <= 86400 ? { hour:'numeric', minute:'2-digit' } : {}),
  }));
  // Only the plot uses floating point. Keep every dot at its actual time
  // and price, with keyboard access even for overlapping trades.
  const max = $derived(sales.reduce((n,s) => Math.max(n, Number(s.units)/1e9),0));
  const step = $derived(10 ** Math.floor(Math.log10(max / 4)));
  const top = $derived(Math.ceil(max / (4*step)) * 4*step);
  const scale = $derived(new Intl.NumberFormat(settings.language, { maximumSignificantDigits: 3, notation: top < 0.001 ? 'scientific' : top >= 10000 ? 'compact' : 'standard' }));
  const dots = $derived(sales.map(s => ({
    x: end === start ? 50 : 100*(s.at-start)/(end-start),
    y: 100*(1-Number(s.units)/1e9/top),
  })));
  let picked = $state.raw<Sale>();
  const index = $derived(picked ? Math.max(0,sales.indexOf(picked)) : 0);
  const sale = $derived(sales[index]!);
  const name = $derived(pieceName(collection,sale.n) + ' · #' + numbered(sale.n));
  function point(e: PointerEvent & {currentTarget: HTMLElement}) {
    const box = e.currentTarget.getBoundingClientRect();
    let min = Infinity;
    let best = 0;
    dots.forEach(({x,y},i) => {
      const distance = (x*box.width/100 - e.clientX + box.left)**2 + (y*box.height/100 - e.clientY + box.top)**2;
      if (distance < min) { min = distance; best = i; }
    });
    picked = sales[best];
  }
</script>

<div class="chart">
  <button onclick={() => open(sale.n)}>
    <span><b>{name}</b><time>{date.format(sale.at*1000)}</time></span>
    <strong>{toOrn(sale.units)} ORN</strong><ChevronRight size={16}/>
  </button>
  <div class="plot">
    <span class="unit">ORN</span>
    {#each [0,1,2,3,4] as i}
      <div class="line" style:top={i*25+'%'}><span>{scale.format(top*(4-i)/4)}</span></div>
    {/each}
    <div class="guide" style:left={dots[index]!.x+'%'}></div>
    {#each dots as dot,i}
      <i class:active={i===index} style:left={dot.x+'%'} style:top={dot.y+'%'}></i>
    {/each}
    <input type="range" min="0" max={sales.length-1} value={sales.length-1-index}
      aria-label={t('Sale history')} aria-valuetext={name+' · '+toOrn(sale.units)+' ORN · '+date.format(sale.at*1000)}
      oninput={e => picked = sales[sales.length-1-e.currentTarget.valueAsNumber]}/>
    <div class="hit" aria-hidden="true" onpointerdown={point} onpointermove={point}></div>
  </div>
  <div class="dates">
    <span>{short.format(start*1000)}</span>
    {#if start !== end}<span class="mid">{short.format((start+end)*500)}</span><span>{short.format(end*1000)}</span>{/if}
  </div>
</div>

<style>
  .chart { border:1px solid var(--stroke); border-radius:15px; padding:16px 22px 14px; background:var(--panel); }
  button { display:flex; align-items:center; width:100%; gap:10px; text-align:start; font-size:14px; color:var(--ink); background:transparent; padding:0; border:0; cursor:pointer; }
  button span { display:flex; align-items:baseline; gap:6px 15px; flex-wrap:wrap; overflow-wrap:anywhere; }
  button:hover b { text-decoration:underline; }
  strong { margin-left:auto; flex:none; }
  time,.dates,.line { font-size:12px; color:var(--dim); }
  .plot { height:clamp(145px,19cqi,220px); position:relative; margin:38px 4px 15px 52px; }
  .line { position:absolute; width:100%; border-top:1px dashed var(--stroke); }
  .unit { white-space:nowrap; position:absolute; top:-27px; right:calc(100% + 12px); font-size:10px; color:var(--dim); }
  .line span { white-space:nowrap; position:absolute; right:calc(100% + 12px); top:0; transform:translateY(-50%); }
  .guide { position:absolute; inset-block:0; border-left:1px solid var(--dim); opacity:.45; }
  i { position:absolute; background:var(--accent); width:8px; height:8px; border-radius:50%; transform:translate(-50%,-50%); opacity:.65; }
  .active { width:12px; height:12px; opacity:1; box-shadow:0 0 0 2px var(--panel),0 0 0 3px var(--accent); z-index:1; }
  .dates { display:flex; justify-content:space-between; margin-left:45px; }
  .hit,input { position:absolute; inset:0; width:100%; height:100%; margin:0; opacity:0; }
  .hit { z-index:2; cursor:crosshair; touch-action:pan-y; }
  .plot:focus-within { outline:1px solid var(--accent); outline-offset:9px; }
  @container cbx (max-width:590px) {
    .chart { padding:14px; }
    .mid { display:none; }
    button span { display:grid; min-width:0; }
    strong { max-width:42%; overflow-wrap:anywhere; text-align:right; }
    .dates { margin-left:20px; font-size:11px; }
    .plot { margin-left:46px; }
  }
</style>
