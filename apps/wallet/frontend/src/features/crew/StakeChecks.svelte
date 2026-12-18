<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import Alert from '@lucide/svelte/icons/circle-alert';
  import type { CrewGoal } from '../../services/community.ts';
  import { shareLimit, validatorLabel } from './crew.ts';
  import { display } from '../../preferences.svelte.ts';

  let { goal }: { goal: CrewGoal } = $props();
  const { t, format, settings } = display();
  const shares = $derived(goal.split ?? []);
  const limit = $derived(shareLimit(goal.target));
  const rows = $derived(goal.validator_stakes ?? []);
  const gap = $derived(rows.find(row => row.extra_orn));
  function amount(value: string) {
    // A fraction below the 100 ORN minimum must not round up to 100.
    const n = Number(value);
    if (n > 0 && n < 0.01) return '< ' + format('{0} ORN', 0.01);
    if (n > 99.99 && n < 100) return '< ' + format('{0} ORN', 100);
    return format('{0} ORN', n.toLocaleString(settings.language, { maximumFractionDigits: 2 }));
  }
  const color = (index: number) => index === 0 && shares.length && !goal.balanced ? '#eeb678'
    : ['#aca1ef', '#74cfc1', '#f2a6d5', '#88bef8'][index % 4];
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
    {#if !rows.length}
      {@render criterion(t('Largest share'), largest, format('Max. {0}', limit), !!goal.balanced)}
    {/if}
    {#if shares.length}
      <span class="split" aria-hidden="true">
        {#each shares as share, i}<i style:flex-grow={share} style:background={color(i)}></i>{/each}
      </span>
    {/if}
    {#if rows.length}
      {#each rows as row, i (row.address)}
        <span class="validator">
          <i style:background={color(i)}></i>
          <bdi title={row.address}>{validatorLabel(row, rows)}</bdi>
          <span class="amount" title={row.held + ' ORN'}>{amount(row.held)}</span>
          <strong class:over={i === 0 && !goal.balanced && !!shares.length}>{i === 0 && shares.length ? largest : (shares[i] ?? 0).toLocaleString(settings.language) + '%'}</strong>
          {#if amount(row.held) !== amount(row.current)}
            <span class="now">{t('Now')} · {amount(row.current)}</span>
          {/if}
        </span>
      {/each}
      {#if gap || rows.some(row => amount(row.held) !== amount(row.current)) || !goal.balanced || goal.done < goal.target}
        <span class="hint">
          {#if gap}<span>{format('Another {0} ORN on {1} would bring the current split within the limit.', gap.extra_orn, validatorLabel(gap, rows))}</span>{/if}
          {t('New stake counts from next Monday (UTC).')}
        </span>
      {/if}
    {:else if shares.length}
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
  .validator { display: grid; align-items: baseline; grid-template-columns: 8px minmax(0, 1fr) auto minmax(46px, auto); column-gap: 7px; font-variant-numeric: tabular-nums; }
  .validator i { width: 8px; height: 8px; border-radius: 50%; }
  .validator bdi, .hint { overflow-wrap: anywhere; }
  .validator bdi, .validator strong, .hint span { color: var(--ink); }
  .validator strong.over { color: #eeb678; }
  .validator strong, .now { text-align: end; }
  .now { grid-column: 2 / -1; }
  .hint span { display: block; margin-bottom: 2px; }
  @container (max-width: 355px) {
    .validator { grid-template-columns: 8px minmax(0, 1fr) auto; }
    .validator strong { grid-column: 3; grid-row: 1; }
    .amount, .now { grid-column: 2 / -1; text-align: start; }
  }
  @container (max-width: 370px) {
    .criterion { grid-template-columns: auto 1fr; row-gap: 1px; }
    .number { grid-column: 2; text-align: start; }
  }
</style>
