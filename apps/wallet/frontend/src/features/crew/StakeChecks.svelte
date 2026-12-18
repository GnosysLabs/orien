<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import Alert from '@lucide/svelte/icons/circle-alert';
  import type { CrewGoal } from '../../services/community.ts';
  import { display } from '../../preferences.svelte.ts';

  let { goal }: { goal: CrewGoal } = $props();
  const { t, format, settings } = display();
  const shares = $derived(goal.split ?? []);
  const limit = $derived(goal.target === 2 ? '66⅔%' : '50%');
  // Market tests exact base units, but sends percentages rounded to tenths.
  // At a rounding boundary show the correct side of the limit.
  const largest = $derived.by(() => {
    const share = shares[0];
    if (share === undefined) return '—';
    if (goal.target === 2 && share === 66.7 && goal.balanced) return '≤ ' + limit;
    if (goal.target !== 2 && share === 50 && !goal.balanced) return '> ' + limit;
    return share.toLocaleString(settings.language) + '%';
  });
</script>

{#snippet criterion(label: string, current: string | number, threshold: string, passes: boolean)}
  <span class="criterion" class:passes>
    {#if passes}<Check size={14}/>{:else}<Alert size={14}/>{/if}
    <span>{label}</span>
    <span class="number"><strong>{current}</strong> · {threshold}</span>
  </span>
{/snippet}

<div class="checks">
  {#if goal.goal === 'stake_hold'}
    {@render criterion(t('ORN held this week'), goal.done.toLocaleString(settings.language), format('Min. {0}', goal.target), goal.done >= goal.target)}
    {@render criterion(t('Members with 100+ ORN'), goal.holders ?? 0, format('Min. {0}', 3), (goal.holders ?? 0) >= 3)}
  {:else if (goal.open ?? 0) >= 2}
    {@render criterion(t('Validators with 100+ ORN'), goal.done, format('Min. {0}', goal.target), goal.done >= goal.target)}
    {@render criterion(t('Largest share'), largest, format('Max. {0}', limit), !!goal.balanced)}
    {#if shares.length}
      <span class="split" aria-hidden="true">
        {#each shares as share}<i style:flex-grow={share} class:over={!goal.balanced && share === shares[0]}></i>{/each}
      </span>
      <span>{format('Crew split · {0}', shares.map(p => p.toLocaleString(settings.language) + '%').join(' / '))}</span>
    {/if}
  {/if}
</div>

<style>
  .checks { display: grid; gap: 6px; min-width: 0; color: var(--dim); font-size: 12.5px; line-height: 1.35; }
  .criterion { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 6px; overflow-wrap: anywhere; }
  .number { font-variant-numeric: tabular-nums; text-align: end; }
  .criterion :global(svg), strong { color: #eeb678; }
  .passes :global(svg) { color: #7fe0b5; }
  .passes strong { color: var(--ink); }
  .split { display: flex; gap: 2px; height: 6px; border-radius: 4px; overflow: hidden; margin-top: 2px; }
  .split i { background: #aca1ef; }
  .split i:nth-child(even) { background: #74cfc1; }
  .split i:nth-child(3n) { background: #f2a6d5; }
  .split i.over { background: #eeb678; }
  @container (max-width: 370px) {
    .criterion { grid-template-columns: auto 1fr; row-gap: 1px; }
    .number { grid-column: 2; text-align: start; }
  }
</style>
