<script lang="ts">
  import { untrack } from 'svelte';
  import { Tween } from 'svelte/motion';
  import { cubicOut } from 'svelte/easing';
  import { display } from '../../preferences.svelte.ts';

  // A health bar that drains (or fills) smoothly, its number counting with it. `mini` is the bench's thin bar.
  let { hp, max, mini = false, numbers = true }: { hp: number; max: number; mini?: boolean; numbers?: boolean } = $props();
  const { t, format } = display();
  const reduced = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  const tween = new Tween(untrack(() => hp), { duration: reduced ? 0 : 750, easing: cubicOut });
  $effect(() => { tween.target = hp; });
  const share = $derived(Math.max(0, Math.min(100, 100 * tween.current / Math.max(1, max))));
</script>

<span class="hp" class:mini>
  <span class="bar" role="meter" aria-label={t('Health')} aria-valuemin={0} aria-valuemax={max} aria-valuenow={hp}
    class:mid={share <= 50 && share > 22} class:low={share <= 22}><i style:width={share + '%'}></i></span>
  {#if numbers && !mini}<span class="num">{format('{0} / {1}', Math.max(0, Math.round(tween.current)), max)}</span>{/if}
</span>

<style>
  .hp { display: grid; gap: 3px; width: 100%; min-width: 0; }
  .bar { display: block; height: 9px; background: color-mix(in srgb, var(--ink) 12%, transparent); overflow: hidden; border-radius: 2px;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ink) 10%, transparent); }
  .mini .bar { height: 4px; }
  .bar i { display: block; height: 100%; background: linear-gradient(90deg, #5fcf7a, #a6ead6); }
  .bar.mid i { background: linear-gradient(90deg, #f2b84b, #ffd98a); }
  .bar.low i { background: linear-gradient(90deg, #ef5b4f, #ff9a7a); }
  .num { justify-self: end; font-size: 13px; font-weight: 650; font-variant-numeric: tabular-nums; white-space: nowrap; }
</style>
