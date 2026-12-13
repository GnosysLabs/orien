<script lang="ts">
  import ArrowDownLeft from '@lucide/svelte/icons/arrow-down-left';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import Layers from '@lucide/svelte/icons/layers';
  import Pickaxe from '@lucide/svelte/icons/pickaxe';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import type { ActivityEntry } from '../../services/wallet.ts';
  import { formatAmount } from '../../services/amount.ts';
  import { display } from '../../preferences.svelte.ts';
  import { describe, displayedAmount } from './activity.ts';

  let { entry, clock }: { entry: ActivityEntry; clock: Intl.DateTimeFormat } = $props();
  const view = display();
  const { t } = view;
  const row = $derived(describe(entry));
  const amount = $derived(displayedAmount(entry));
  const received = $derived(entry.direction === 'received');
  const date = $derived(new Date(entry.time * 1000));
  const sign = $derived(received ? '+' : '−');
  const subtitle = $derived.by(() => {
    const id = entry.counterparty;
    if (!id || !row.party) return t(row.subtitle);
    const party = id.length > 24 ? id.slice(0, 8) + '…' + id.slice(-6) : id;
    if (row.party === 'behind') return view.pack.behind.replace('{0}', () => party);
    const prefix = row.party === 'to' ? 'To' : row.party === 'locked' ? 'Locked payment from' : 'From';
    return t(prefix) + ' ' + party;
  });
</script>

<details>
  <summary>
    <span class="icon" class:received>
      {#if entry.kind === 'mining'}
        <Pickaxe size={17} />
      {:else if entry.kind === 'fees' || entry.note || entry.kind === 'unstaked'}
        <Layers size={17} />
      {:else if received}
        <ArrowDownLeft size={18} />
      {:else}
        <ArrowUpRight size={18} />
      {/if}
    </span>
    <span class="message">
      <strong>{t(row.title)}</strong>
      <small>{subtitle}</small>
    </span>
    <span class="value">
      <strong class:received>{sign}{formatAmount(amount, view.expanded)}</strong>
      <small><time datetime={date.toISOString()}>{clock.format(date)}</time></small>
    </span>
    <span class="arrow"><ChevronDown size={14} /></span>
  </summary>
  <dl>
    <div><dt>{t('Amount')}</dt><dd>{sign}{formatAmount(amount, true)} ORN</dd></div>
    {#if entry.fee && entry.note !== 'commission' && entry.note !== 'unstake'}
      <div><dt>{t('Fee')}</dt><dd>{entry.fee} ORN</dd></div>
    {/if}
    {#if entry.counterparty}
      <div><dt>{entry.direction === 'sent' ? t('To') : t('From')}</dt><dd>{entry.counterparty}</dd></div>
    {/if}
    <div><dt>{t('Time')}</dt><dd>{date.toLocaleString(view.settings.language)}</dd></div>
  </dl>
</details>

<style>
  details:not(:first-child) { border-top: 1px solid var(--line); }
  summary { display: flex; align-items: center; gap: 12px; padding: 13px 16px; cursor: pointer; list-style: none; }
  summary::-webkit-details-marker { display: none; }
  summary:focus-visible { outline-offset: -3px; }
  @media (hover: hover) { summary:hover { background: var(--surface-hover); } }
  .icon { display: grid; place-items: center; flex: none; width: 36px; height: 36px; border-radius: 50%; background: var(--ground); }
  .received { color: var(--good); }
  .icon.received { background: #83cfad1a; }
  strong, small { display: block; }
  strong { font-size: 14px; font-weight: 550; }
  small { color: var(--dim); font-size: 12px; margin-top: 3px; }
  .message { flex: 1; min-width: 0; }
  .message small { text-overflow: ellipsis; overflow: hidden; white-space: nowrap; }
  .value { text-align: right; max-width: 54%; overflow-wrap: anywhere; font-variant-numeric: tabular-nums; }
  .arrow { display: flex; color: var(--dim); }
  details[open] .arrow { transform: rotate(180deg); }
  dl { margin: 0; padding: 12px 18px; font-size: 13px; background: var(--ground); }
  dl div { display: flex; justify-content: space-between; gap: 16px; padding: 4px 0; }
  dt { color: var(--dim); }
  dd { margin: 0; text-align: right; overflow-wrap: anywhere; user-select: text; -webkit-user-select: text; }
  @media (max-width: 460px) {
    summary { padding: 12px; gap: 9px; }
    .icon { width: 32px; height: 32px; }
    .arrow { display: none; }
    .message strong { font-size: 13px; }
  }
</style>
