<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { dateFormatter, type RegisterEntry } from './achievements.ts';

  const { t, tr, settings } = display();

  const dates = $derived(dateFormatter(settings.language));
  let { entries, count, selected, choose, phone = false }: {
    phone?: boolean;
    entries: RegisterEntry[]; count: number; selected: number; choose(index: number, button: HTMLButtonElement): void;
  } = $props();
</script>

<div class="register">
  <div class="tally"><span>{count === entries.length ? t('Collection complete') : t('Stamps earned')}</span>
    <strong>{count} / {entries.length}</strong>
  </div>
  {#each entries as entry}
    <button style:--ink={entry.ink} aria-pressed={selected === entry.index} aria-haspopup={phone ? 'dialog' : undefined}
      onclick={event => choose(entry.index, event.currentTarget)}>
      <svg viewBox="0 0 22 22" fill="none" stroke="currentColor" aria-hidden="true">
        <circle cx="11" cy="11" r="9" stroke-width="1.35"/>
        {#if entry.earnedAt !== undefined}
          <path d="m5 10 5 5L19 4" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>
        {/if}
      </svg>
      <span>{entry.hidden ? t('Secret stamp') : tr(entry.title)}</span>
      <small>{entry.hidden ? t('Hint') : entry.earnedAt === undefined ? (entry.progress ? tr(entry.progress) : t('How to earn')) : entry.earnedAt === null ? t('Stamp earned') : dates.format(entry.earnedAt * 1000).toLocaleUpperCase(settings.language)}</small>
    </button>
  {/each}
</div>

<style>
  .register { position:absolute; inset:10% 6.5% 8%; display:grid; grid-template-rows:1.24fr repeat(9,1fr); container-type:inline-size; }
  .tally, button { display:flex; align-items:center; gap:2.5cqw; }
  .tally { color:#794328; font:normal 6.7cqw Georgia,serif; border-bottom:3px double #36556b75; }
  strong, small { margin-left:auto; font:600 3.6cqw ui-monospace,monospace; letter-spacing:.025em; }
  strong { font-size:4.4cqw; }
  button { text-align:left; color:#17394a; background:none; border-bottom:1px dotted #4462706b; font:500 4.4cqw system-ui; padding:0 1.2cqw; }
  button[aria-pressed=true],button:hover { background:#10565210; color:var(--ink); }
  button:focus-visible { outline:2px solid #345866; }
  svg { width:6cqw; flex:none; color:var(--ink); }
  small { white-space:nowrap; color:#395663; text-transform:uppercase; }

  :global(.phone) .register { inset:36px 5% 28px; grid-template-rows:1fr repeat(9,minmax(44px,1fr)); }
  :global(.phone) .tally { font-size:5.5cqw; }
  :global(.phone) button { min-height:44px; }
  :global(.phone) small { white-space:normal; text-align:right; max-width:48%; }
</style>
