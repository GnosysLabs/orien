<script lang="ts">
  import Cloud from '@lucide/svelte/icons/cloud';
  import CloudSun from '@lucide/svelte/icons/cloud-sun';
  import CloudRain from '@lucide/svelte/icons/cloud-rain';
  import Snowflake from '@lucide/svelte/icons/snowflake';
  import Haze from '@lucide/svelte/icons/haze';
  import Sun from '@lucide/svelte/icons/sun';
  import Moon from '@lucide/svelte/icons/moon';
  import { live } from './live.svelte.ts';
  import type { NexusSession } from './session.svelte.ts';
  import type { Place } from './places.ts';
  import type { Snippet } from 'svelte';

  let {
    session,
    place,
    now,
    full,
    single,
    children,
  }: {
    session: NexusSession;
    place: Place;
    now: number;
    full: boolean;
    single: boolean;
    children: Snippet;
  } = $props();
  type Series = Record<string, number[]> & { time: number[] };
  type Data = {
    current: {
      temperature_2m: number;
      weather_code: number;
      apparent_temperature: number;
      relative_humidity_2m: number;
      wind_speed_10m: number;
      is_day: number;
      time: number;
    };
    minutely_15: Series;
    hourly: Series;
    daily: Series;
  };
  const feed = live<Data>(
    () => session,
    () => ({ kind: 'weather', lat: place.lat, lon: place.lon }),
    900000
  );
  const data = $derived(feed.data);
  const c = $derived(data?.current);
  const us = $derived(session.board.fahrenheit);
  const temp = (n?: number) => (n == null ? '—' : Math.round(us ? n * 1.8 + 32 : n) + '°');
  const wind = (n?: number) => (n == null ? '—' : Math.round(us ? n * 0.62137 : n) + (us ? ' mph' : ' km/h'));
  const pct = (n?: number) => (n == null ? '—' : n + '%');
  function condition(code?: number, night = false) {
    if (code == null) return { name: 'Unavailable', Icon: Cloud };
    if (code <= 1) return { name: night ? 'Clear' : 'Sunny', Icon: night ? Moon : Sun };
    if (code <= 3)
      return { name: code === 2 ? 'Partly cloudy' : 'Overcast', Icon: code === 2 && !night ? CloudSun : Cloud };
    if (code < 50) return { name: 'Fog', Icon: Haze };
    if ((code >= 71 && code <= 77) || code === 85 || code === 86) return { name: 'Snow', Icon: Snowflake };
    return {
      name: code >= 95 ? 'Thunderstorms' : code >= 80 ? 'Showers' : code >= 60 ? 'Rain' : 'Drizzle',
      Icon: CloudRain,
    };
  }
  const time = (t: number) =>
    new Date(t * 1000).toLocaleTimeString(undefined, { timeZone: place.zone, hour: 'numeric', minute: '2-digit' });
  const hours = $derived(
    data?.hourly.time
      .map((time, i) => ({ time, i }))
      .filter((h) => h.time * 1000 > now)
      .slice(0, full ? 24 : 5) ?? []
  );
  const rain = $derived(
    data?.minutely_15.time
      .map((time, i) => ({ time, mm: data?.minutely_15.precipitation?.[i] }))
      .filter((h) => h.time * 1000 > now)
      .slice(0, 8) ?? []
  );
  const peak = $derived(Math.max(0.1, ...rain.map((h) => h.mm ?? 0)));
  const total = $derived(rain.reduce((sum, h) => sum + (h.mm ?? 0), 0));
</script>

{#if data && c && c.temperature_2m != null}
  {@const {name,Icon} = condition(c.weather_code,!c.is_day)}
  <div class="line current">
    <Icon size={full?36:26}/>
    <div>{#if !full}<b>{place.name}</b>{/if}<small>{name} · Feels like {temp(c.apparent_temperature)}</small></div>
    <strong>{temp(c.temperature_2m)}{us?'F':'C'}</strong>
  </div>
  {#if full}
    <div class="line"><small>Humidity <b>{pct(c.relative_humidity_2m)}</b></small><small>Wind <b>{wind(c.wind_speed_10m)}</b></small><small>UV max <b>{data.daily.uv_index_max?.[0] ?? '—'}</b></small></div>
    {#if rain.length===8 && rain.every(h=>h.mm!=null)}
      <div class="line"><b>Next two hours</b><small>{total ? (us?(total/25.4).toFixed(3)+' in':total.toFixed(2)+' mm') : 'No precipitation expected'}</small></div>
      {#if total>0}<div class="rain">
        {#each rain as h}
          <div title={time(h.time)+' · '+h.mm+' mm'}><i style:height={Math.max(3,(h.mm??0)*100/peak)+'%'}></i></div>
        {/each}
      </div>
      <div class="line"><small>15-minute estimates</small><small>Until {time(rain[rain.length-1]!.time)}</small></div>{/if}
    {/if}
    <h3>Next 24 hours</h3>
  {/if}
  {#if full || single}
    <div class="strip" class:full>
      {#each hours as h}
        {@const info = condition(data.hourly.weather_code?.[h.i],data.hourly.is_day?.[h.i]===0)}
        <div title={info.name}>
          <small>{time(h.time).replace(':00','')}</small>
          <info.Icon size={17}/><b>{temp(data.hourly.temperature_2m?.[h.i])}</b>
          <small class="water">{pct(data.hourly.precipitation_probability?.[h.i])}</small>
          {#if full}<small>{wind(data.hourly.wind_speed_10m?.[h.i])}</small><small>Humidity {pct(data.hourly.relative_humidity_2m?.[h.i])}</small>{/if}
        </div>
      {/each}
    </div>
  {/if}
  {#if full}
    <h3>Seven days</h3>
    {#each data.daily.time as t,i}
      {@const info = condition(data.daily.weather_code?.[i])}
      <div class="line daily">
        <b>{i===0?'Today':new Date(t*1000).toLocaleDateString(undefined,{timeZone:place.zone,weekday:'short'})}</b>
        <info.Icon size={17}/><small>{info.name}</small>
        <small class="water">{pct(data.daily.precipitation_probability_max?.[i])}</small>
        <span>{temp(data.daily.temperature_2m_min?.[i])} / {temp(data.daily.temperature_2m_max?.[i])}</span>
      </div>
    {/each}
    <small>Open-Meteo · {time(c.time)} local time · Precipitation estimates may be interpolated</small>
  {/if}
  {#if feed.failed}<small>Showing the last forecast</small>{/if}
{:else if feed.failed}
  {@render children()}
  {#if full}<button class="action" onclick={feed.retry}>Retry Open-Meteo</button>{/if}
{:else}
  <p>{place.name} · Updating forecast…</p>
{/if}

<style>
  .current div{flex:1;min-width:0;overflow-wrap:anywhere}
  .current small{display:block;margin-top:3px}
  .current strong{font-size:25px;letter-spacing:-.04em}
  .strip,.rain{display:flex;justify-content:space-between;gap:3px}
  .strip.full{overflow-x:auto;padding-bottom:10px}
  .strip div{display:grid;justify-items:center;gap:7px;white-space:nowrap}
  .strip.full div{padding:10px;min-width:105px;background:var(--surface);border-radius:10px}
  .strip small{font-size:11px}
  h3{font-size:14px;margin:22px 0 12px}
  .daily{display:grid;grid-template-columns:44px 18px 1fr auto auto;gap:6px}
  .water{color:var(--accent)}
  .rain div{height:42px;flex:1;display:flex;align-items:end;background:var(--surface);border-radius:4px}
  .rain i{width:100%;background:var(--accent);border-radius:4px}
</style>
