<script lang="ts">
  import Calendar from '@lucide/svelte/icons/calendar-days';
  import X from '@lucide/svelte/icons/x';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import History from '@lucide/svelte/icons/history';
  import ListFilter from '@lucide/svelte/icons/list-filter';
  import Sort from '@lucide/svelte/icons/arrow-down-up';
  import Dropdown from '../../components/Dropdown.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { compact, directions, filters, groupDays, periods, type Filter, type Period, type Row } from './activity.ts';
  import type { ActivityProfiles } from './profiles.ts';
  import ActivityRow from './ActivityRow.svelte';
  import Suspicious from './Suspicious.svelte';
  import Loading from '../../components/Loading.svelte';
  import { phone } from '../../platform.ts';

  let { entries: all, profiles, unit, selected, select, filter, setFilter, period = $bindable(),
    party, partyName, clearParty, clearFilters, unavailable = false, loading = false, footer, emptyText }: {
    entries: Row[]; profiles?: ActivityProfiles; unit: string; selected?: string;
    select: (entry: Row) => void; unavailable?: boolean;
    /** Still reading: a loader, never the copy saved last time. */
    loading?: boolean; footer?: import('svelte').Snippet; emptyText?: string;
    filter: Filter; setFilter: (next: Filter) => void; period: Period;
    party?: string; partyName?: string; clearParty: () => void; clearFilters: () => void;
  } = $props();
  const { t, settings } = display();
  const entries = $derived(all.filter(entry => !entry.imitates));
  const suspicious = $derived(all.filter(entry => entry.imitates));
  const pageSize = 30;
  let limit = $state(pageSize);
  let oldest = $state(false);
  const active = $derived(!!party || filter !== 'All' || period !== 'All time');
  $effect(() => {
    // Start on the first page after a change to the filters or order.
    void [unit, party, filter, period, oldest];
    limit = pageSize;
  });
  const visible = $derived(oldest ? entries.slice(-limit).reverse() : entries.slice(0, limit));
  $effect(() => { if (!settings.hidden && !loading) profiles?.lookup(visible); });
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
    <h2 id="activity-title">{t('Activity')}{#if active && !settings.hidden && !loading}<span class="ui-chip" aria-live="polite">{entries.length}</span>{/if}</h2>
    <div class="controls">
    <Dropdown variant="compact" label={t('Filter')} icon={ListFilter} value={filter} onchange={setFilter}
      filtered={filter !== 'All'} text={filter === 'All' ? t('Filter') : undefined}
      options={(unit === 'ORN' ? filters : directions).map(value => ({ value, label: t(value) }))}/>
    <Dropdown variant="compact" label={t('Date')} icon={Calendar} value={period} onchange={value => period = value}
      filtered={period !== 'All time'} options={periods.map(value => ({ value, label: t(value) }))}/>
    <Dropdown variant="compact" label={t('Sort by')} icon={Sort} value={oldest} onchange={value => oldest = value}
      bare={phone} filtered={phone && oldest}
      options={[{ value: false, label: t('Newest first') }, { value: true, label: t('Oldest first') }]}/>
    {#if active && !settings.hidden}
      <button class="clear" onclick={clearFilters} aria-label={t('Clear') + ' · ' + t('Filter')}>{t('Clear')}</button>
    {/if}
    </div>
    {#if active && !settings.hidden}
      {#if party}
        <div class="applied">
          <button class="ui-chip on" title={party} onclick={clearParty}>
            <span>{partyName ? partyName + ' · ' : ''}{compact(party)}</span><X size={12}/>
          </button>
        </div>
      {/if}
    {/if}
  </header>

  {#if settings.hidden}
    <div class="empty"><EyeOff size={23}/><button class="action" onclick={() => settings.hidden = false}>{t('Show balance')}</button></div>
  {:else if loading}
    <div class="empty"><Loading/></div>
  {:else}
    {#if suspicious.length}
      <Suspicious count={suspicious.length}>
        {#each suspicious as entry (entry.key)}
          <ActivityRow {entry} {clock} {unit} {select} selected={entry.key === selected} />
        {/each}
      </Suspicious>
    {/if}
    {#each days as day (day.date.getTime())}
      <div class="day">
        <h3>{dayName(day.date)} <span>{day.date.toLocaleDateString(settings.language, {
          month: 'short', day: 'numeric', year: day.date.getFullYear() === new Date().getFullYear() ? undefined : 'numeric',
        })}</span></h3>
        {#each day.entries as entry (entry.key)}
          <ActivityRow entry={profiles?.identify(entry) ?? entry} {clock} {unit} {select} selected={entry.key === selected} />
        {/each}
      </div>
    {:else}
      <div class="empty"><History size={23}/>{active && !unavailable ? t('No results') : emptyText ?? t(unavailable ? 'Not available' : 'No payments yet')}</div>
    {/each}
    {#if limit < entries.length}<button class="action more" onclick={() => limit += pageSize}>{t('Show more')}</button>{:else}{@render footer?.()}{/if}
  {/if}
</section>

<style>
  .day { container: activity / inline-size; }
  header { display: flex; align-items: center; flex-wrap: wrap; gap: 9px; padding: 21px 0 16px; }
  h2 { font-size: 15px; font-weight: 560; letter-spacing: -.015em; margin-right: auto; }
  h2 span { color: var(--dim); font-weight: 440; font-size: 12px; margin-left: 8px; }
  .applied { display: flex; width: 100%; }
  .applied span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .clear { font-size: 12px; color: var(--dim); min-height: 26px; }
  .clear:hover { color: var(--ink); }
  h3 { display: flex; gap: 8px; align-items: center; font-size: 12px; font-weight: 550; color: var(--quiet); min-height: 32px; margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); background: var(--rail); border-block: 1px solid var(--stroke); }
  h3 span { font-weight: 420; color: var(--dim); }
  .more { display: block; margin: 16px auto; }
  .controls { display: contents; }
  /* iPhone: the title, then the filters as one row of chips that fits the
     width (sort is just its icon). Never a sideways scroll. */
  :global(.phone) header { padding: 20px 0 12px; gap: 10px; }
  :global(.phone) h2 { width: 100%; font-size: 1.25rem; font-weight: 650; letter-spacing: -.02em; }
  :global(.phone) h2 span { font-size: .875rem; }
  :global(.phone) .controls { display: flex; flex-wrap: wrap; gap: 8px; flex: 1 1 100%; min-width: 0; }
  :global(.phone) .controls :global(.select) { flex: none; max-width: 100%; min-height: 36px; padding: 0 12px; border-radius: 18px; font-size: .875rem; }
  :global(.phone) .controls :global(.select.bare) { width: 36px; padding: 0; }
  :global(.phone) .clear { flex: none; min-height: 36px; padding: 0 10px; font-size: .875rem; color: var(--accent); }
  :global(.phone) h3 { min-height: 34px; font-size: 12.5px; }
</style>
