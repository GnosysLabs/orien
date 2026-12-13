<script lang="ts">
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import History from '@lucide/svelte/icons/history';
  import ListFilter from '@lucide/svelte/icons/list-filter';
  import Sort from '@lucide/svelte/icons/arrow-down-up';
  import Down from '@lucide/svelte/icons/chevron-down';
  import type { Unit } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import { filters, groupDays, type Row } from './activity.ts';
  import ActivityRow from './ActivityRow.svelte';

  let { entries, unit, selected, select, searching, unavailable = false }: {
    entries: Row[]; unit: Unit; selected?: string;
    select: (entry: Row) => void; searching: boolean; unavailable?: boolean;
  } = $props();
  const { t, settings } = display();
  const pageSize = 30;
  let limit = $state(pageSize);
  let oldest = $state(false);
  const days = $derived(groupDays(oldest ? entries.slice(-limit).reverse() : entries.slice(0, limit)));
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));

  function dayName(date: Date) {
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    if (date.getTime() === today.getTime()) return t('Today');
    today.setDate(today.getDate() - 1);
    if (date.getTime() === today.getTime()) return t('Yesterday');
    return date.toLocaleDateString(settings.language, { weekday: 'long' });
  }
</script>

<section aria-labelledby="activity-title">
  <header>
    <h2 id="activity-title">{t('Activity')}</h2>
    {#if unit === 'ORN'}
      <label class="action select" class:filtered={settings.filter !== 'All'}>
        <ListFilter size={15}/>{settings.filter === 'All' ? t('Filter') : t(settings.filter)}
        <select aria-label={t('Filter')} bind:value={settings.filter} onchange={() => limit = pageSize}>
          {#each filters as filter}<option value={filter}>{t(filter)}</option>{/each}
        </select>
      </label>
    {/if}
    <label class="action select">
      <Sort size={14}/>{t(oldest ? 'Oldest first' : 'Newest first')}<Down size={12}/>
      <select aria-label={t('Sort by')} bind:value={oldest} onchange={() => limit = pageSize}>
        <option value={false}>{t('Newest first')}</option>
        <option value={true}>{t('Oldest first')}</option>
      </select>
    </label>
  </header>

  {#if settings.hidden}
    <div class="empty"><EyeOff size={23}/><button class="action" onclick={() => settings.hidden = false}>{t('Show balance')}</button></div>
  {:else}
    {#each days as day (day.date.getTime())}
      <div class="day">
        <h3>{dayName(day.date)} <span>{day.date.toLocaleDateString(settings.language, {
          month: 'short', day: 'numeric', year: day.date.getFullYear() === new Date().getFullYear() ? undefined : 'numeric',
        })}</span></h3>
        {#each day.entries as entry (entry.key)}
          <ActivityRow {entry} {clock} {unit} {select} selected={entry.key === selected} />
        {/each}
      </div>
    {:else}
      <div class="empty"><History size={23}/>{t(searching ? 'No results' : unavailable ? 'Not available' : unit === 'ORN' && settings.filter === 'Rewards' ? 'No rewards yet' : 'No payments yet')}</div>
    {/each}
    {#if limit < entries.length}<button class="action more" onclick={() => limit += pageSize}>{t('Show more')}</button>{/if}
  {/if}
</section>

<style>
  header { display: flex; align-items: center; flex-wrap: wrap; gap: 9px; padding: 21px 0 16px; }
  h2 { font-size: 15px; font-weight: 560; letter-spacing: -.015em; margin-right: auto; }
  .select { padding: 0 8px; font-size: 12px; font-weight: 460; min-height: 26px; color: var(--quiet); border-radius: 5px; }
  .filtered { background: var(--selected); color: var(--ink); }
  h3 { display: flex; gap: 8px; align-items: center; font-size: 12px; font-weight: 550; color: var(--quiet); min-height: 32px; padding: 0 12px; margin: 0 -12px; background: var(--rail); border-radius: 5px; }
  h3 span { font-weight: 420; color: var(--dim); }
  .day + .day { margin-top: 9px; }
  .more { display: block; margin: 16px auto; }
  @media (max-width: 740px) { .select { min-height: 36px; } }
</style>
