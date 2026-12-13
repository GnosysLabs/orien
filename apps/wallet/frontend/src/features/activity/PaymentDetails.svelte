<script lang="ts">
  import Wallet from '@lucide/svelte/icons/wallet';
  import Search from '@lucide/svelte/icons/search';
  import Copy from '@lucide/svelte/icons/copy';
  import type { Unit } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import { formatAmount } from '../../services/amount.ts';
  import Mark from '../../components/Mark.svelte';
  import { assets } from '../home/panels.ts';
  import { describe, displayedAmount, type Row } from './activity.ts';

  let { entry, name, unit, search }: {
    entry: Row; name: string; unit: Unit; search: (term: string) => void;
  } = $props();
  const { t, settings } = display();
  const received = $derived(entry.direction === 'received');
  const row = $derived(describe(entry));
  const amount = $derived(formatAmount(displayedAmount(entry), true));
  const party = $derived(entry.name || entry.counterparty);
  const initials = $derived(party?.split(/\s+/).slice(0, 2).map(word => word[0]).join('').toUpperCase());
  const feeOnly = $derived(entry.note === 'unstake' || entry.note === 'commission');
  let copied = $state<'Copied' | 'Not available' | null>(null);

  async function copyAmount() {
    try {
      await navigator.clipboard.writeText(amount.replaceAll(',', ''));
      copied = 'Copied';
    } catch { copied = 'Not available'; }
  }
</script>

<div class="summary">
  <h3>{received ? '+' : '−'}{amount} <small>{unit}</small></h3>
  {#if entry.confirmed}<span><i></i>{t('Confirmed')}</span>{/if}
</div>
<div class="recipient">
  {#if initials}<span>{initials}</span>{/if}
  <div>
    <strong>{party || t(row.title)}</strong>
    {#if entry.name && entry.counterparty}<code>{entry.counterparty}</code>
    {:else}<p>{t(party ? row.title : row.subtitle)}</p>{/if}
  </div>
</div>
<dl>
  <div><dt>{t(received ? 'To' : 'From')}</dt><dd><Wallet size={15}/>{name}</dd></div>
  <div><dt>{t('Network')}</dt><dd><Mark unit={unit === 'USDC' ? 'SOL' : unit}/>{unit === 'ORN' ? assets.ORN : assets.SOL}</dd></div>
  <div><dt>{t('Date')}</dt><dd>{new Date(entry.time * 1000).toLocaleString(settings.language, { year: 'numeric', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })}</dd></div>
</dl>
<dl>
  <div><dt>{t(feeOnly ? 'Network fee' : 'Amount')}</dt><dd>{amount} {unit}</dd></div>
  {#if entry.fee && !feeOnly}
    <div><dt>{t('Network fee')}</dt><dd>{entry.fee} {unit}</dd></div>
  {/if}
  {#if entry.total}
    <div class="sum"><dt>{t('Total')}</dt><dd>{entry.total} {unit}</dd></div>
  {/if}
</dl>
<footer>
  {#if party}
    <button onclick={() => search(party!)}><Search size={15}/><span>{t('Search')} · {party}</span></button>
  {/if}
  <button onclick={copyAmount}><Copy size={15}/><span aria-live="polite">{copied ? t(copied) : t('Copy') + ' · ' + amount + ' ' + unit}</span></button>
</footer>

<style>
  .summary, .summary span, .recipient, dl div, dd, button { display: flex; gap: 7px; align-items: center; }
  .summary { justify-content: space-between; margin: 6px 0 20px; flex-wrap: wrap; }
  h3 { font-weight: 530; letter-spacing: -.032em; font-size: 26px; line-height: 1.25; }
  h3 small { font-size: 16px; letter-spacing: 0; font-weight: 460; color: var(--dim); }
  .summary span { font-size: 12px; color: var(--quiet); }
  i { width: 7px; height: 7px; border-radius: 50%; background: #38b989; }
  .recipient { gap: 10px; padding-bottom: 24px; font-size: 13px; }
  .recipient span { width: 32px; height: 32px; border-radius: 50%; background: var(--selected); flex: none; display: grid; place-items: center; color: var(--quiet); font-size: 11.5px; font-weight: 550; }
  strong { font-weight: 550; }
  code, p { color: var(--dim); display: block; font-size: 11.5px; margin-top: 3px; }
  .recipient div { user-select: text; -webkit-user-select: text; }
  dl, footer { border-top: 1px solid var(--stroke); padding: 14px 0; }
  dl div { min-height: 34px; font-size: 12.75px; color: var(--dim); justify-content: space-between; }
  dd { color: var(--ink); font-weight: 465; text-align: right; font-variant-numeric: tabular-nums; }
  .sum,.sum dd { font-weight: 560; color: var(--ink); }
  button { min-height: 32px; font-size: 12.5px; text-align: left; color: var(--quiet); gap: 9px; max-width: 100%; }
  button:hover { color: var(--ink); }
  button span { white-space: nowrap; text-overflow: ellipsis; overflow: hidden; }
</style>
