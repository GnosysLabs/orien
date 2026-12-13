<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { hashrate } from '../../services/explorer.ts';
  import type { Point } from '../../services/miner.ts';

  let { points, now, active }: { points: Point[]; now: number; active: boolean } = $props();
  const { t } = display();
  const id = $props.id();
  const samples = $derived(points.filter(p => p.time >= now - 1_800_000));
  const peak = $derived(Math.max(0, ...samples.map(p => p.speed)));
  const x = (point: Point) => 1000 - (now - point.time) / 1800;
  const y = (point: Point) => 108 - point.speed / (peak || 1) * 94;
  const line = $derived(samples.map(p => x(p).toFixed(2) + ',' + y(p).toFixed(2)).join(' '));
  const first = $derived(samples[0]);
  const last = $derived(samples[samples.length - 1]);
</script>

<div class="chart">
  <div class="scale">
    <span>{peak ? hashrate(peak) : ''}</span>
    <span>{t('Last 30 minutes')}</span>
  </div>
  {#if first && last && first !== last && peak}
    <svg role="img" aria-label={t('Your speed') + ' · ' + t('Last 30 minutes')} viewBox="0 0 1000 110" preserveAspectRatio="none">
      <defs>
        <linearGradient {id} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="currentColor" stop-opacity=".27"/>
          <stop offset="1" stop-color="currentColor" stop-opacity=".01"/>
        </linearGradient>
      </defs>
      <polygon points={x(first) + ',110 ' + line + ' ' + x(last) + ',110'} fill={'url(#' + id + ')'}/>
      <polyline points={line} fill="none" stroke="currentColor" stroke-width="1.8" vector-effect="non-scaling-stroke" stroke-linejoin="round"/>
    </svg>
  {:else}
    <div class="placeholder">{active ? t('Waiting for mining to get going.') : t('Start mining to see your speed here.')}</div>
  {/if}
  <div class="scale">
    <span>{t('30 min ago')}</span><span>15 min</span><span>{t('now')}</span>
  </div>
</div>

<style>
  .scale { display: flex; justify-content: space-between; font-size: 11.5px; color: var(--dim); }
  svg, .placeholder { width: 100%; height: 124px; margin: 6px 0 8px; color: var(--accent);
    background: linear-gradient(var(--divider) 1px, transparent 1px) 0 0 / 100% 33.333%;
    border-bottom: 1px solid var(--divider); }
  .placeholder { display: grid; place-items: center; text-align: center; color: var(--dim); }
</style>
