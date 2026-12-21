<script lang="ts">
  import { getMoonIllumination, getTimes } from 'suncalc';
  import Dropdown from '../../components/Dropdown.svelte';
  import { paint, type Quake } from './planet.ts';
  import { locations, presets } from './places.ts';
  import { live, visible } from './live.svelte.ts';
  import type { NexusSession } from './session.svelte.ts';

  let {
    session,
    kind,
    now,
    full,
    visit,
  }: {
    session: NexusSession;
    kind: 'moon' | 'sunrise' | 'earth' | 'daylight';
    now: number;
    full: boolean;
    visit: (url: string) => void;
  } = $props();
  const saved = $derived(locations(session));
  const cities = $derived([...saved, ...presets.filter((c) => !saved.some((p) => p.name === c.name))]);
  let city = $state('');
  const place = $derived(cities.find((c) => c.name === (city || session.local('sun-city', ''))) ?? cities[0]!);
  const sun = $derived.by(() => {
    const { lat, lon, zone } = place;
    const parts = new Intl.DateTimeFormat('en-GB', {
      timeZone: zone,
      year: 'numeric',
      month: 'numeric',
      day: 'numeric',
      hour: 'numeric',
      minute: 'numeric',
      hourCycle: 'h23',
    }).formatToParts(now);
    const part = (k: string) => Number(parts.find((p) => p.type === k)?.value);
    const offset =
      Date.UTC(part('year'), part('month') - 1, part('day'), part('hour'), part('minute')) / 60000 -
      Math.floor(now / 60000);
    return getTimes(new Date(now), lat, lon, 0, offset);
  });
  const time = (d: Date | null) =>
    d?.toLocaleTimeString(undefined, { timeZone: place.zone, hour: 'numeric', minute: '2-digit' }) ?? '—';
  const moon = $derived(getMoonIllumination(new Date(now)));
  const names = [
    'New moon',
    'Waxing crescent',
    'First quarter',
    'Waxing gibbous',
    'Full moon',
    'Waning gibbous',
    'Last quarter',
    'Waning crescent',
  ];
  function phases(start: number) {
    const rows = [];
    let quarter = Math.floor(getMoonIllumination(new Date(start)).phase * 4);
    for (let day = 1; day <= 32; day++) {
      let hi = start + day * 86400000,
        lo = hi - 86400000;
      const next = Math.floor(getMoonIllumination(new Date(hi)).phase * 4);
      if (next === quarter) continue;
      while (hi - lo > 30000) {
        const mid = (lo + hi) / 2;
        if (Math.floor(getMoonIllumination(new Date(mid)).phase * 4) === quarter) lo = mid;
        else hi = mid;
      }
      rows.push({ name: names[2 * next], at: new Date(hi), quarter: next });
      quarter = next;
      if (rows.length === 4) break;
    }
    return rows;
  }
  const quakes = live<Quake[]>(
    () => session,
    () => (kind === 'earth' ? { kind: 'quakes' } : undefined),
    300000
  );
  let canvas = $state<HTMLCanvasElement>();
  let onScreen = $state(false);
  let center = $state(0);
  let spinning = $state(!matchMedia('(prefers-reduced-motion: reduce)').matches);
  $effect(() => {
    const node = canvas,
      date = new Date(now),
      flat = kind === 'daylight',
      events = quakes.data ?? [];
    if (!node || !onScreen) return;
    paint(node, flat, center, date, events);
    if (!flat && spinning) {
      const timer = setTimeout(() => {
        center = (center + 1) % 360;
      }, 125);
      return () => clearTimeout(timer);
    }
  });
</script>

{#if kind==='moon'}
  {@const calendar=phases(now)}
  <div class="orbit">
    <svg viewBox="-52 -52 104 104" width={full?192:98} role="img" aria-label="Illuminated moon">
      <defs><radialGradient id="nx-moon" cx="38%" cy="30%" r="70%"><stop stop-color="#fffbe8"/><stop offset="1" stop-color="#b2b7dd"/></radialGradient></defs>
      <circle r="50" fill="#23263e"/>
      <path transform={moon.phase>.5?'scale(-1 1)':''} fill="url(#nx-moon)"
        d={'M0 -50 A50 50 0 0 1 0 50 A'+Math.abs(50-100*moon.fraction)+' 50 0 0 '+(moon.fraction>.5?1:0)+' 0 -50'}/>
      {#each [[-16,-23,10],[21,4,13],[8,24,7],[-28,17,6],[19,-22,4]] as p}
        <circle cx={p[0]} cy={p[1]} r={p[2]} fill="#535774" opacity=".16"/>
      {/each}
    </svg>
    <div><b>{names[Math.round(moon.phase*8)%8]}</b><p>{(moon.fraction*100).toFixed(1)}% illuminated</p>
    <small>Next full moon · {calendar.find(p=>p.quarter===2)?.at.toLocaleDateString()}</small></div>
  </div>
  {#if full}{#each calendar as p}<div class="line"><b>{p.name}</b><small>{p.at.toLocaleString()}</small></div>{/each}{/if}
{:else if kind==='sunrise'}
  {#if full}
    <Dropdown label="Sun location" value={place.name} options={cities.map(p=>({value:p.name,label:p.name}))}
      onchange={value=>{city=value;session.store('sun-city',city);}}/>
  {/if}
  <div class="line"><b>{place.name}</b><small>{time(new Date(now))}</small></div>
  {#if sun.sunrise && sun.sunset}
    {@const minutes=Math.round((+sun.sunset- +sun.sunrise)/60000)}
    {@const f=(now- +sun.sunrise)/(+sun.sunset- +sun.sunrise)}
    <svg class="arc" viewBox="0 0 300 93" aria-hidden="true">
      <path d="M10 82 Q150 -57 290 82" fill="none" stroke="var(--dim)" stroke-dasharray="4 5"/>
      <path d="M0 82H300" stroke="var(--stroke)"/>
      {#if f>=0 && f<=1}<circle cx={10+280*f} cy={82-278*f*(1-f)} r="9" fill="#ffbd55"/>{/if}
    </svg>
    <div class="line"><b>{time(sun.sunrise)}</b><small>{Math.floor(minutes/60)}h {minutes%60}m daylight</small><b>{time(sun.sunset)}</b></div>
  {:else}<p>{sun.alwaysUp?'Midnight sun':sun.alwaysDown?'Polar night':'No sunrise and sunset pair today'}</p>{/if}
  {#if full}
    {#each [['Dawn',sun.dawn],['Sunrise',sun.sunrise],['Solar noon',sun.solarNoon],['Sunset',sun.sunset],['Dusk',sun.dusk]] as row}
      <div class="line"><b>{row[0]}</b>{time(row[1] as Date|null)}</div>
    {/each}
  {/if}
{:else}
  {@const flat=kind==='daylight'}
  <canvas bind:this={canvas} use:visible={v=>onScreen=v} class:flat class:full width={flat?760:full?416:228} height={flat?380:full?416:228} aria-label={flat?'Global daylight':'Earth with recent earthquakes'}></canvas>
  {#if flat}
    <div class="line"><small>Gold dot · Solar noon overhead</small><b>{new Date(now).toISOString().slice(11,16)} UTC</b></div>
    {#if full}{#each session.board.clocks as name}
      {@const c=presets.find(p=>p.name===name)}
      {#if c}<div class="line"><b>{name}</b>{new Date(now).toLocaleTimeString(undefined,{timeZone:c.zone,hour:'numeric',minute:'2-digit'})}</div>{/if}
    {/each}{/if}
  {:else}
    {#if full}
      <div class="line"><button class="action" onclick={()=>spinning=!spinning}>{spinning?'Pause':'Rotate'}</button>
        <input type="range" min="0" max="360" aria-label="Globe rotation" bind:value={center} oninput={()=>spinning=false}/>
        <button class="action" onclick={()=>visit('https://earthquake.usgs.gov/')}>USGS</button></div>
    {/if}
    {#if quakes.data}<p>{quakes.data.length} earthquakes · M2.5+ · past 24h · USGS</p>{/if}
    {#if quakes.failed}<small>Earthquake updates unavailable</small>{:else if !quakes.data}<small>Checking USGS…</small>{/if}
    {#if full}{#each quakes.data??[] as q}
      <button class="line" onclick={()=>{spinning=false;center=(q.lon+360)%360;}}><b>M{q.mag.toFixed(1)}</b><span>{q.place}</span><small>{new Date(q.time).toLocaleString()}</small></button>
    {/each}{/if}
  {/if}
{/if}

<style>
  .orbit{display:flex;align-items:center;justify-content:center;gap:7%;padding-block:14px}
  .orbit svg{flex-shrink:0;filter:drop-shadow(0 0 14px #929bd731)}
  .orbit b{font-size:17px}
  .orbit p{margin:6px 0}
  canvas,.arc{display:block;margin:auto;max-width:100%;width:154px}
  canvas.full{width:350px}
  canvas.flat{width:min(100%,760px);border-radius:10px}
  .arc{width:min(100%,440px)}
  input{min-width:0;flex:1}
</style>
