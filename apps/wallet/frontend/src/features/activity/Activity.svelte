<script lang="ts">
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import History from '@lucide/svelte/icons/history';
  import type { ActivityEntry } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import { filters, groupDays, matches } from './activity.ts';
  import ActivityRow from './ActivityRow.svelte';

  let { entries }: { entries: readonly ActivityEntry[] } = $props();
  const view = display();
  const { t, settings } = view;
  const pageSize = 20;
  let limit = $state(pageSize);
  const filtered = $derived(entries.filter(entry => matches(entry, settings.filter)));
  const days = $derived(groupDays(filtered.slice(0, limit)));
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));

  function dayName(date: Date) {
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    if (date.getTime() === today.getTime()) return t('Today');
    const yesterday = new Date(today);
    yesterday.setDate(today.getDate() - 1);
    if (date.getTime() === yesterday.getTime()) return t('Yesterday');
    return date.toLocaleDateString(settings.language, {
      month: 'long', day: 'numeric', year: date.getFullYear() === today.getFullYear() ? undefined : 'numeric',
    });
  }
</script>

<section aria-labelledby="activity-title">
  <header>
    <h2 id="activity-title">{t('Activity')}</h2>
    <div role="group" aria-label={t('Activity')}>
      {#each filters as filter}
        <button aria-pressed={settings.filter === filter}
          onclick={() => { settings.filter = filter; limit = pageSize; }}>{t(filter)}</button>
      {/each}
    </div>
  </header>
  {#if settings.hidden}
    <div class="empty">
      <EyeOff size={25} />
      <button class="pill" onclick={() => settings.hidden = false}>{t('Show balance')}</button>
    </div>
  {:else}
    {#each days as day (day.date.getTime())}
      <h3>{dayName(day.date)}</h3>
      <div class="list">
        {#each day.entries as entry (entry)}
          <ActivityRow {entry} {clock} />
        {/each}
      </div>
    {:else}
      <div class="empty"><History size={25} />{t(settings.filter === 'Rewards' ? 'No rewards yet' : 'No payments yet')}</div>
    {/each}
    {#if limit < filtered.length}
      <button class="pill more" onclick={() => limit += pageSize}>{t('Show more')}</button>
    {/if}
  {/if}
</section>

<style>
  header, [role=group] { display: flex; align-items: center; flex-wrap: wrap; }
  header { gap: 10px; justify-content: space-between; }
  h2 { font-size: 21px; line-height: 1.2; letter-spacing: -0.025em; margin: 0; font-weight: 620; }
  [role=group] { padding: 3px; background: var(--ground); border-radius: 13px; gap: 2px; }
  [role=group] button { flex: 1 1 auto; font-size: 13px; padding: 7px 14px; border-radius: 10px; color: var(--dim); font-weight: 500; }
  [role=group] button[aria-pressed=true] { background: var(--surface-hover); color: var(--ink); box-shadow: 0 1px 5px #0002; }
  [role=group] button:hover { color: var(--ink); }
  h3 { margin: 21px 2px 9px; font-size: 13px; font-weight: 500; color: var(--dim); }
  .list { border: 1px solid var(--line); border-radius: 18px; background: var(--surface); overflow: hidden; }
  .empty { min-height: 220px; display: grid; justify-items: center; align-content: center; gap: 16px; color: var(--dim); }
  .more { display: block; margin: 16px auto 0; }
  @media (max-width: 740px) {
    [role=group] button { padding: 9px 12px; }
    h2 { font-size: 19px; }
    h3 { margin-top: 16px; }
  }
</style>
