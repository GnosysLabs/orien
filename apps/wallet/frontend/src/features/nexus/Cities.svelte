<script lang="ts">
  import Cloud from '@lucide/svelte/icons/cloud';
  import Haze from '@lucide/svelte/icons/haze';
  import CloudSun from '@lucide/svelte/icons/cloud-sun';
  import CloudMoon from '@lucide/svelte/icons/cloud-moon';
  import CloudRain from '@lucide/svelte/icons/cloud-rain';
  import Sun from '@lucide/svelte/icons/sun';
  import Snowflake from '@lucide/svelte/icons/snowflake';
  import Moon from '@lucide/svelte/icons/moon';
  import Plus from '@lucide/svelte/icons/plus';
  import Search from '@lucide/svelte/icons/search';
  import Replace from '@lucide/svelte/icons/arrow-left-right';
  import Up from '@lucide/svelte/icons/arrow-up';
  import Down from '@lucide/svelte/icons/arrow-down';
  import Modal from '../../components/Modal.svelte';
  import X from '@lucide/svelte/icons/x';
  import Forecast from './Forecast.svelte';
  import {locations,presets,type Place} from './places.ts';
  import {read} from './live.svelte.ts';
  import { forecast } from './board.ts';
  import type { NexusSession } from './session.svelte.ts';

  let { session, full, weather, now }: { session:NexusSession; full:boolean; weather:boolean; now:number } = $props();
  const board = $derived(session.board);
  let local = $state.raw<Place[] | null>();
  const places = $derived(locations(session,local));
  const cities = $derived(weather ? places.map(p=>p.name) : board.clocks);
  type Result = {name:string; country?:string; admin1?:string; latitude:number; longitude:number; timezone:string};
  let results = $state.raw<Place[]>([]);
  let status = $state('');
  let sequence = 0;
  function alreadySelected(place:Place) {
    return places.some(p=>p.name===place.name ||
      (p.zone===place.zone && Math.abs(p.lat-place.lat)<0.01 && Math.abs(p.lon-place.lon)<0.01));
  }
  function knownZone(zone:string) {
    if (!zone) return false;
    try { new Intl.DateTimeFormat(undefined,{timeZone:zone}); return true; }
    catch { return false; }
  }
  async function search() {
    const id = ++sequence;
    status = 'Searching…';
    results = [];
    try {
      const reply = await read<{results?:Result[]}>(session,{kind:'places',query:query.trim()});
      if (sequence !== id) return;
      results = (reply.results ?? []).filter(r=>knownZone(r.timezone)).map(r=>({
        name:[...new Set([r.name,r.admin1,r.country].filter(Boolean))].join(', '),
        zone:r.timezone,lat:r.latitude,lon:r.longitude
      })).filter(r=>!alreadySelected(r));
      status = results.length ? '' : 'No new locations found.';
    } catch { if (sequence === id) status = 'Location search unavailable.'; }
  }
  function setPlace(i:number,place?:Place) {
    const next = places.slice();
    next.splice(i,1,...(place?[place]:[]));
    const custom = next.some(p=>!presets.some(c=>c.name===p.name));
    session.store('places',custom?next:null);
    local = custom ? next : null;
    if (!custom) session.update({cities:next.map(p=>p.name)});
    picking = null;
  }
  const directory = $derived(new Map(weather ? presets.map(p=>[p.name,p.zone] as const) : session.feeds.cities));
  const temp = (v:number) => Math.round(board.fahrenheit ? v*1.8+32 : v) + '°';
  const icon = (s:string) => /snow|sleet/.test(s) ? Snowflake : /rain|thunder/.test(s) ? CloudRain :
    s.includes('fog') ? Haze : /partly|fair/.test(s) ? s.includes('night') ? CloudMoon : CloudSun :
    s.includes('clear') ? s.includes('night') ? Moon : Sun : Cloud;
  function conditions(symbol:string) {
    return symbol.split('_')[0]?.replace(/(light|heavy|partly|clear)(?=[a-z])/g,'$1 ')
      .replace('showers',' showers').replace('andthunder',' and thunder');
  }
  function edit(index:number, value?:string) {
    if (weather) return setPlace(index,presets.find(p=>p.name===value));
    const next = cities.slice();
    next.splice(index,1,...(value ? [value] : []));
    session.update({clocks:next});
  }
  const limit = $derived(weather ? 2 : 8);
  let picking = $state<string | null>(null);
  let query = $state('');
  let editing = $state(false);
  const clean = (s:string) => s.normalize('NFD').replace(/\p{M}/gu,'').toLowerCase().trim();
  const matches = $derived([...directory].filter(([name]) => !cities.includes(name) && clean(name).includes(clean(query))
    && (!weather || !alreadySelected(presets.find(p=>p.name===name)!))));
  function pick(city = '') {
    query = '';
    sequence++;
    status = '';
    results = [];
    picking = city;
  }
  function choose(name?: string) {
    if (!name || picking === null || cities.includes(name)) return;
    const index = picking ? cities.indexOf(picking) : cities.length;
    if (index >= 0 && index < limit) edit(index,name);
    picking = null;
  }
  function move(i:number, direction:number) {
    const next = cities.slice();
    next.splice(i,1);
    next.splice(i+direction,0,cities[i]!);
    session.update({clocks:next});
  }
  const localZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const time = (ms:number,zone:string) => new Date(ms).toLocaleTimeString(undefined, { timeZone:zone,hour:'numeric',minute:'2-digit' });
  const date = (ms:number,zone:string) => new Date(ms).toLocaleDateString(undefined,{timeZone:zone,weekday:'short',month:'short',day:'numeric'});
  function hourLabel(ms:number,zone:string) {
    const at = new Date(ms);
    const minute = at.toLocaleTimeString('en-GB',{timeZone:zone,minute:'numeric'});
    return Number(minute) ? time(ms,zone) : at.toLocaleTimeString(undefined,{timeZone:zone,hour:'numeric'});
  }
  function clock(ms:number,zone:string) {
    const parts = new Intl.DateTimeFormat('en-GB',{timeZone:zone,year:'numeric',month:'numeric',day:'numeric',hour:'numeric',minute:'numeric',hourCycle:'h23'}).formatToParts(ms);
    const get = (field:string) => Number(parts.find(p => p.type === field)?.value);
    const hour = get('hour'), minute = get('minute');
    const local = new Date(ms);
    const diff = (Date.UTC(get('year'), get('month')-1, get('day'), hour, minute) -
      Date.UTC(local.getFullYear(),local.getMonth(),local.getDate(),local.getHours(),local.getMinutes())) / 60000;
    const delta = [Math.floor(Math.abs(diff)/60) ? Math.floor(Math.abs(diff)/60)+'h' : '', Math.abs(diff)%60 ? Math.abs(diff)%60+'m' : ''].filter(Boolean).join(' ');
    return {hour,minute,day:hour >= 6 && hour < 18, difference: !diff ? 'Same time' : delta + (diff > 0 ? ' ahead' : ' behind')};
  }
</script>

{#snippet actions(city:string, i:number)}
  <div class="actions">
    {#if !weather}
      <button class="icon" aria-label={'Move ' + city + ' up'} disabled={!i} onclick={() => move(i,-1)}><Up size={15}/></button>
      <button class="icon" aria-label={'Move ' + city + ' down'} disabled={i === cities.length-1} onclick={() => move(i,1)}><Down size={15}/></button>
    {/if}
    <button class={weather ? 'action' : 'icon'} title="Change city" aria-label={'Change ' + city} onclick={() => pick(city)}>
      <Replace size={15}/>{#if weather}Change{/if}
    </button>
    {#if cities.length > 1}
      <button class="icon remove" title="Remove city" aria-label={'Remove ' + city} onclick={() => edit(i)}><X size={16}/></button>
    {/if}
  </div>
{/snippet}

{#if full}
  <div class="tools cities">
    {#if weather}
      <div class="units" role="group" aria-label="Temperature unit">
        {#each [false,true] as fahrenheit}
          <button class:chosen={board.fahrenheit === fahrenheit} aria-pressed={board.fahrenheit === fahrenheit}
            onclick={() => { if (board.fahrenheit !== fahrenheit) session.update({fahrenheit}); }}>{fahrenheit ? '°F' : '°C'}</button>
        {/each}
      </div>
    {:else}
      <div class="local"><small>Your time</small><b>{time(now,localZone)}</b></div>
    {/if}
    <small class="count">{cities.length} of {limit} cities</small>
    {#if !weather}
      <button class="action" onclick={() => editing = !editing}>{editing ? 'Done' : 'Edit cities'}</button>
    {/if}
    {#if cities.length < limit}
      <button class="action primary" onclick={() => pick()}><Plus size={15}/>Add city</button>
    {/if}
  </div>
  {#if weather && places.some(p=>!presets.some(c=>c.name===p.name))}
    <div class="line"><small>Locations on this device</small>
      <button class="action" onclick={()=>{session.store('places',null);local=null;}}>Use board cities</button>
    </div>
  {/if}
  {#if picking !== null}
    <Modal title={picking ? 'Replace ' + picking : 'Add city'} close={() => picking = null} submit={() => weather && query.trim().length>=2 ? void search() : choose(matches[0]?.[0])}>
      <label class="search city-search"><Search size={16}/><input type="search" bind:value={query} aria-label="Search cities" maxlength="100" oninput={()=>{sequence++;status="";results=[];}} placeholder={weather?"City or postal code":"Search cities"}/></label>
      {#if weather}
        <p>Custom locations stay on this device. Search uses Open-Meteo and GeoNames.</p>
        <button class="action" disabled={status==='Searching…' || query.trim().length<2} onclick={search}>Search worldwide</button>
        <p aria-live="polite">{status}</p>
      {/if}
      <div class="results">
        {#each results as p}
          <button class="line" onclick={()=>setPlace(picking?cities.indexOf(picking):cities.length,p)}><b>{p.name}</b><small>{time(now,p.zone)}</small><Plus size={15}/></button>
        {/each}
        {#each matches as [name,zone] (name)}
          <button class="line" onclick={() => choose(name)}><b>{name}</b><small>{time(now,zone)}</small><Plus size={15}/></button>
        {:else}
          {#if directory.size}{#if !weather}<p>No matching cities available.</p>{/if}
          {:else if session.checking}<p>Loading cities…</p>
          {:else}<p>City list unavailable.</p><button class="action" onclick={() => session.refresh()}>Retry</button>{/if}
        {/each}
      </div>
    </Modal>
  {/if}
{/if}

{#if weather}
  <div class="forecasts" class:full class:double={cities.length === 2}>
    {#each cities as city, i (city)}
      {@const zone = places[i]?.zone}
      {@const feed = session.feeds.weather?.[city]}
      {@const data = forecast(feed?.data ?? [],zone ?? 'UTC',now)}
      {@const current = data.hours[0]}
      <section>
        {#if full}
          <div class="city-head">
            <div><h2>{city}</h2>{#if zone}<small>{date(now,zone)} · {time(now,zone)}</small>{/if}</div>
            {@render actions(city,i)}
          </div>
        {/if}
        <Forecast {session} {full} {now} place={places[i]!} single={cities.length===1}>
        {#if current && zone}
          <small>MET Norway · Backup forecast</small>
          {@const Icon = icon(current.symbol)}
          <div class="forecast">
            <Icon size={full ? 37 : 25}/>
            <div>{#if !full}<b>{city}</b>{/if}<small>{conditions(current.symbol)}</small></div>
            <strong>{temp(current.temp)}{board.fahrenheit ? 'F' : 'C'}</strong>
          </div>
          {#if full || cities.length === 1}
            {#if full}<h3>Next 12 hours</h3>{/if}
            <div class="hours">
              {#each data.hours.slice(0,full ? 12 : 5) as h,j}
                {@const Hour = icon(h.symbol)}
                <div title={conditions(h.symbol)}><small>{!j && h.time <= now ? 'Now' : hourLabel(h.time,zone)}</small>
                  <Hour size={full ? 19 : 16}/><span>{temp(h.temp)}</span></div>
              {/each}
            </div>
          {/if}
          {#if full}
            {@const low = Math.min(...data.days.map(d => d.min))}
            {@const span = Math.max(1,Math.max(...data.days.map(d => d.max))-low)}
            <h3>Daily forecast</h3>
            {#each data.days as d}
              <div class="day">
                <b>{date(d.time,zone) === date(now,zone) ? 'Today' : new Date(d.time).toLocaleDateString(undefined,{weekday:'long',timeZone:zone})}</b>
                <small>{temp(d.min)}</small>
                <div class="range"><i style:--start={(d.min-low)/span*100+'%'} style:width={(d.max-d.min)/span*100+'%'}></i></div>
                <span>{temp(d.max)}</span>
              </div>
            {/each}
          {/if}
          {#if feed && (feed.stale || session.offline || full)}
            <small class="updated">{feed.stale || session.offline ? 'Last forecast' : 'Updated'} · {new Date(feed.at * 1000).toLocaleString()}</small>
          {/if}
        {:else}
          <p>{full ? '' : city + ' · '}{feed?.loading || session.checking ? 'Updating forecast…' : 'Forecast unavailable'}</p>
          {#if full && feed && !feed.loading && !session.checking}<button class="action" onclick={() => session.refresh()}>Retry</button>{/if}
        {/if}
        </Forecast>
      </section>
    {/each}
  </div>
{:else}
  {#each cities as city,i (city)}
    {@const zone = directory.get(city)}
    {#if zone}
      {@const c = clock(now, zone)}
      {#if full}
        <div class="world">
          <svg class:daytime={c.day} width="46" height="46" viewBox="0 0 48 48" aria-hidden="true">
            <circle cx="24" cy="24" r="23"/>
            {#each Array(12) as _,n}<path d="M24 4v2" transform={'rotate('+n*30+' 24 24)'}/>{/each}
            <path d="M24 24V13" transform={'rotate('+(c.hour*30+c.minute/2)+' 24 24)'} stroke-width="2.5"/>
            <path d="M24 26V8" transform={'rotate('+c.minute*6+' 24 24)'} stroke-width="1.5"/>
          </svg>
          <div class="place"><h2>{city}</h2><small>{c.difference}</small></div>
          <div class="reading"><strong>{time(now,zone)}</strong><small>{date(now,zone)}</small></div>
          {#if editing}{@render actions(city,i)}{/if}
        </div>
      {:else}
        <div class="line clock">
          {#if c.day}<Sun size={15}/>{:else}<Moon size={15}/>{/if}
          <b>{city}</b>
          <small>{new Date(now).toLocaleDateString(undefined,{timeZone:zone,weekday:'short'})} {new Date(now).toLocaleDateString(undefined,{timeZone:zone,day:'numeric'})}</small>
          <b>{time(now,zone)}</b>
        </div>
      {/if}
    {:else}
      <div class="line"><p>{city} · {session.checking ? 'Loading…' : 'City data unavailable'}</p>{#if full && editing}{@render actions(city,i)}{/if}</div>
    {/if}
  {/each}
{/if}
<style>
  .forecast { display:flex; align-items:center; gap:12px; min-height:54px; }
  .forecast small { display:block; margin-top:2px; text-transform:capitalize; }
  .forecast b { font-size:14px; }
  .forecast strong { margin-left:auto; font-size:26px; letter-spacing:-.04em; font-weight:530; }
  .forecast :global(svg), .hours :global(svg) { color:var(--accent); }
  .hours { display:flex; justify-content:space-between; gap:7px; overflow:auto; margin:14px 0 6px; }
  .hours div { display:grid; gap:7px; justify-items:center; }
  .hours span { font-weight:520; }
  .line.clock { display:grid; grid-template-columns:16px minmax(0,1fr) auto minmax(82px,1fr); gap:9px; color:var(--dim); }
  .clock b:last-child { text-align:right; white-space:nowrap; font-size:14px; }
  .cities .count { margin-left:auto; margin-right:6px; }
  .units, .actions, .local, .city-head, .world { display:flex; align-items:center; gap:10px; }
  .units { padding:3px; gap:2px; border:1px solid var(--stroke); border-radius:10px; }
  .units button { min-width:46px; }
  .actions { gap:3px; }
  .actions button:hover:enabled { background:var(--selected); color:var(--ink); }
  .actions .remove:hover { color:var(--danger,#f28e80); }
  .search.city-search { width:100%; padding:11px; }
  .search.city-search input { width:100%; max-width:none; }
  .results { height:min(42vh,360px); overflow-y:auto; }
  .results button { padding-inline:8px; overflow-wrap:anywhere; }
  .city-head > div:first-child { min-width:0; overflow-wrap:anywhere; }
  .results button:hover { background:var(--surface); }
  .results small { margin-left:auto; }
  .results :global(svg) { color:var(--accent); }
  h2,h3 { margin:0; letter-spacing:-.015em; font-size:17px; font-weight:570; }
  h3 { font-size:13px; margin:24px 0 10px; }
  .forecasts section { min-width:0; }
  .forecasts:not(.full), .forecasts:not(.full) section { display:flex; flex:1; flex-direction:column; }
  .forecasts:not(.full) .forecast { flex:1; }
  .forecasts:not(.full) section + section { border-top:1px solid var(--nx-rule); margin-top:7px; padding-top:8px; }
  .forecasts.full { display:grid; gap:calc(var(--pad) * 2); }
  .city-head { padding-top:22px; justify-content:space-between; }
  .city-head small, .world small, .updated { display:block; margin-top:4px; }
  .full .forecast { margin:16px 0; }
  .full .forecast small { color:var(--quiet); font-size:15px; }
  .full .forecast strong { font-size:38px; }
  .full .hours { display:grid; grid-template-columns:repeat(12,minmax(0,1fr)); gap:14px 4px; padding:16px 6px; border-radius:12px; background:var(--surface); }
  .full .hours div { gap:9px; }
  .hours small { white-space:nowrap; font-size:11px; }
  .day { display:grid; grid-template-columns:1fr 42px 1.25fr 42px; gap:10px; align-items:center; padding:11px 0; }
  .day + .day, .world + .world { border-top:1px solid var(--nx-rule); }
  .day small { text-align:right; }
  .range { position:relative; height:5px; border-radius:4px; background:var(--stroke); }
  .range i { position:absolute; left:min(var(--start),100% - 4px); height:100%; min-width:4px; border-radius:inherit; background:var(--accent); }
  .updated { padding-top:12px; }
  .world { padding:18px 4px; gap:18px; }
  .world svg { flex-shrink:0; stroke:var(--quiet); stroke-linecap:round; fill:var(--surface); }
  .world svg.daytime { fill:var(--ink); stroke:var(--background); }
  .reading { text-align:right; margin-left:auto; white-space:nowrap; }
  .reading strong { font-size:24px; font-weight:520; letter-spacing:-.03em; }
  @container (min-width:800px) {
    .full.double { grid-template-columns:repeat(2,minmax(0,1fr)); background:linear-gradient(var(--nx-rule),var(--nx-rule)) center / 1px 100% no-repeat; }
    .full.double .hours { grid-template-columns:repeat(6,minmax(0,1fr)); }
  }
  @container (max-width:799px) {
    .full .hours { grid-template-columns:repeat(6,minmax(0,1fr)); }
    .full.double { gap:14px; }
    .full.double section + section { border-top:1px solid var(--stroke); }
    .world { gap:12px; }
    .reading strong { font-size:20px; }
  }
</style>
