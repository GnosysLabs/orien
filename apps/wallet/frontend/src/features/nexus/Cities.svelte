<script lang="ts">
  import Cloud from '@lucide/svelte/icons/cloud';
  import Haze from '@lucide/svelte/icons/haze';
  import CloudSun from '@lucide/svelte/icons/cloud-sun';
  import CloudMoon from '@lucide/svelte/icons/cloud-moon';
  import CloudRain from '@lucide/svelte/icons/cloud-rain';
  import Sun from '@lucide/svelte/icons/sun';
  import Snowflake from '@lucide/svelte/icons/snowflake';
  import Moon from '@lucide/svelte/icons/moon';
  import X from '@lucide/svelte/icons/x';
  import { forecast } from './board.ts';
  import type { NexusSession } from './session.svelte.ts';

  let { session, full, weather, now }: { session:NexusSession; full:boolean; weather:boolean; now:number } = $props();
  const board = $derived(session.board);
  const cities = $derived(weather ? board.cities : board.clocks);
  const directory = $derived(new Map(session.feeds.cities));
  const scale = $derived(board.fahrenheit ? '°F' : '°C');
  const temp = (v:number) => Math.round(board.fahrenheit ? v*1.8+32 : v) + '°';
  const icon = (s:string) => /snow|sleet/.test(s) ? Snowflake : /rain|thunder/.test(s) ? CloudRain :
    s.includes('fog') ? Haze : /partly|fair/.test(s) ? s.includes('night') ? CloudMoon : CloudSun :
    s.includes('clear') ? s.includes('night') ? Moon : Sun : Cloud;
  function conditions(symbol:string) {
    return symbol.split('_')[0]?.replace(/(light|heavy|partly|clear)(?=[a-z])/g,'$1 ')
      .replace('showers',' showers').replace('andthunder',' and thunder');
  }
  function edit(index:number, value?:string) {
    const next = cities.slice();
    next.splice(index,1,...(value ? [value] : []));
    session.update(weather ? {cities:next} : {clocks:next});
  }
</script>

{#if full}
  <div class="tools">
    {#if cities.length < (weather ? 2 : 8)}
      <select aria-label="Add city" onchange={e => { if (e.currentTarget.value) edit(cities.length,e.currentTarget.value); e.currentTarget.value = ''; }}>
        <option value="">Add city</option>
        {#each [...directory.keys()] as name}{#if !cities.includes(name)}<option>{name}</option>{/if}{/each}
      </select>
    {/if}
    {#if weather}<button class="action" onclick={() => session.update({fahrenheit:!board.fahrenheit})}>Use {board.fahrenheit ? '°C' : '°F'}</button>{/if}
  </div>
{/if}
{#each cities as city, i (city)}
  {@const zone = directory.get(city)}
  {#if full}
    <div class="line">
      <select aria-label={'Change ' + city} value={city} onchange={e => edit(i,e.currentTarget.value)}>
        {#each [...directory.keys()] as name}{#if name === city || !cities.includes(name)}<option>{name}</option>{/if}{/each}
      </select>
      {#if cities.length > 1}<button class="icon" aria-label={'Remove ' + city} onclick={() => edit(i)}><X size={16}/></button>{/if}
    </div>
  {/if}
  {#if !zone}<p>{city} · City data unavailable</p>
  {:else if !weather}
    {@const hour = Number(new Date(now).toLocaleTimeString('en-GB',{timeZone:zone,hour:'2-digit',hourCycle:'h23'}))}
    <div class="line clock">
      {#if hour >= 6 && hour < 18}<Sun size={15}/>{:else}<Moon size={15}/>{/if}
      <b>{city}</b>
      <small>{new Date(now).toLocaleDateString(undefined,{timeZone:zone,weekday:'short'})} {new Date(now).toLocaleDateString(undefined,{timeZone:zone,day:'numeric'})}</small>
      <b>{new Date(now).toLocaleTimeString(undefined,{timeZone:zone,hour:'numeric',minute:'2-digit'})}</b>
    </div>
  {:else}
    {@const feed = session.feeds.weather?.[city]}
    {@const data = forecast(feed?.data ?? [],zone,now)}
    {@const current = data.hours[0]}
    {#if current}
      {@const Icon = icon(current.symbol)}
      <div class="forecast">
        <Icon size={25}/>
        <div><b>{city}</b><small>{conditions(current.symbol)}</small></div>
        <strong>{temp(current.temp)}{scale[1]}</strong>
      </div>
      {#if full || cities.length === 1}
        <div class="hours">
          {#each data.hours.slice(0,full ? 12 : 5) as h}
            {@const Hour = icon(h.symbol)}
            <div><small>{new Date(h.time).toLocaleTimeString(undefined,{timeZone:zone,hour:'2-digit',minute:'2-digit',hour12:false})}</small>
              <Hour size={16}/><span>{temp(h.temp)}</span></div>
          {/each}
        </div>
      {/if}
      {#if full}
        {#each data.days as d}
          <div class="line"><b>{new Date(d.time).toLocaleDateString(undefined,{weekday:'long',timeZone:zone})}</b>
            <span>Low {temp(d.min)}　 High {temp(d.max)}</span></div>
        {/each}
      {/if}
      {#if feed?.stale || session.offline || full}<small>Forecast fetched {new Date(feed!.at * 1000).toLocaleString()}</small>{/if}
    {:else}<p>{city} · {feed?.loading || session.checking ? 'Updating forecast…' : 'Forecast unavailable'}</p>{/if}
  {/if}
{/each}
<style>
  .forecast { display:flex; align-items:center; gap:12px; min-height:54px; }
  .forecast + .forecast { border-top:1px solid var(--nx-rule); margin-top:7px; padding-top:8px; }
  .forecast small { display:block; margin-top:2px; text-transform:capitalize; }
  .forecast b { font-size:14px; }
  .forecast strong { margin-left:auto; font-size:26px; letter-spacing:-.04em; font-weight:530; }
  .forecast :global(svg), .hours :global(svg) { color:var(--accent); }
  .hours { display:flex; justify-content:space-between; gap:7px; overflow:auto; margin:14px 0 6px; }
  .hours div { display:grid; gap:7px; justify-items:center; }
  .hours span { font-weight:520; }
  .line.clock { display:grid; grid-template-columns:16px minmax(0,1fr) auto minmax(82px,1fr); gap:9px; color:var(--dim); }
  .clock b:last-child { text-align:right; white-space:nowrap; font-size:14px; }
</style>
