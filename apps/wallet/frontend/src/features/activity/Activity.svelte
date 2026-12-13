<script lang="ts">
  import Calendar from '@lucide/svelte/icons/calendar-days';
  import X from '@lucide/svelte/icons/x';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import History from '@lucide/svelte/icons/history';
  import ListFilter from '@lucide/svelte/icons/list-filter';
  import Sort from '@lucide/svelte/icons/arrow-down-up';
  import Down from '@lucide/svelte/icons/chevron-down';
  import type { Unit } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import { compact, directions, filters, groupDays, periods, type Filter, type Period, type Row } from './activity.ts';
  import type { ActivityProfiles } from './profiles.ts';
  import ActivityRow from './ActivityRow.svelte';

  let { entries, profiles, unit, selected, select, filter, setFilter, period = $bindable(),
    party, partyName, clearParty, clearFilters, unavailable = false }: {
    entries: Row[]; profiles: ActivityProfiles; unit: Unit; selected?: string;
    select: (entry: Row) => void; unavailable?: boolean;
    filter: Filter; setFilter: (next: Filter) => void; period: Period;
    party?: string; partyName?: string; clearParty: () => void; clearFilters: () => void;
  } = $props();
  const { t, settings } = display();
  const pageSize = 30;
  let limit = $state(pageSize);
  let oldest = $state(false);
  const active = $derived(!!party || filter !== 'All' || period !== 'All time');
  $effect(() => {
    // Start on the first page after a change to the filters or order.
    void [party, filter, period, oldest];
    limit = pageSize;
  });
  const visible = $derived(oldest ? entries.slice(-limit).reverse() : entries.slice(0, limit));
  $effect(() => { if (!settings.hidden) profiles.lookup(visible); });
  const days = $derived(groupDays(visible));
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
    <h2 id="activity-title">{t('Activity')}{#if active && !settings.hidden}<span aria-live="polite">{entries.length}</span>{/if}</h2>
    <label class="action select" class:filtered={filter !== 'All'}>
      <ListFilter size={15}/>{filter === 'All' ? t('Filter') : t(filter)}
      <select aria-label={t('Filter')} value={filter} onchange={e => setFilter(e.currentTarget.value as Filter)}>
        {#each unit === 'ORN' ? filters : directions as option}<option value={option}>{t(option)}</option>{/each}
      </select>
    </label>
    <label class="action select" class:filtered={period !== 'All time'}>
      <Calendar size={14}/>{t(period)}
      <select aria-label={t('Date')} bind:value={period}>
        {#each periods as option}<option value={option}>{t(option)}</option>{/each}
      </select>
    </label>
    <label class="action select">
      <Sort size={14}/>{t(oldest ? 'Oldest first' : 'Newest first')}<Down size={12}/>
      <select aria-label={t('Sort by')} bind:value={oldest}>
        <option value={false}>{t('Newest first')}</option>
        <option value={true}>{t('Oldest first')}</option>
      </select>
    </label>
    {#if active && !settings.hidden}
      <button class="clear" onclick={clearFilters} aria-label={t('Clear') + ' · ' + t('Filter')}>{t('Clear')}</button>
      {#if party}
        <div class="applied">
          <button class="action filtered" title={party} onclick={clearParty}>
            <span>{partyName ? partyName + ' · ' : ''}{compact(party)}</span><X size={12}/>
          </button>
        </div>
      {/if}
    {/if}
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
          <ActivityRow entry={profiles.identify(entry)} {clock} {unit} {select} selected={entry.key === selected} />
        {/each}
      </div>
    {:else}
      <div class="empty"><History size={23}/>{t(unavailable ? 'Not available' : active ? 'No results' : 'No payments yet')}</div>
    {/each}
    {#if limit < entries.length}<button class="action more" onclick={() => limit += pageSize}>{t('Show more')}</button>{/if}
  {/if}
</section>

<style>
  header { display: flex; align-items: center; flex-wrap: wrap; gap: 9px; padding: 21px 0 16px; }
  h2 { font-size: 15px; font-weight: 560; letter-spacing: -.015em; margin-right: auto; }
  h2 span { color: var(--dim); font-weight: 440; font-size: 12px; margin-left: 8px; }
  .applied { display: flex; width: 100%; }
  .applied .action { min-width: 0; font-size: 12px; min-height: 26px; padding: 0 7px; }
  .applied span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .clear { font-size: 12px; color: var(--dim); min-height: 26px; }
  .clear:hover { color: var(--ink); }
  .select { padding: 0 8px; font-size: 12px; font-weight: 460; min-height: 26px; color: var(--quiet); border-radius: 5px; }
  .filtered { background: var(--selected); color: var(--ink); }
  h3 { display: flex; gap: 8px; align-items: center; font-size: 12px; font-weight: 550; color: var(--quiet); min-height: 32px; padding: 0 12px; margin: 0 -12px; background: var(--rail); border-radius: 5px; }
  h3 span { font-weight: 420; color: var(--dim); }
  .day + .day { margin-top: 9px; }
  .more { display: block; margin: 16px auto; }
  @media (max-width: 740px) { .select { min-height: 36px; } }
</style>
