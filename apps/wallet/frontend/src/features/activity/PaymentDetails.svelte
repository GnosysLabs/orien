<script lang="ts">
  import Wallet from '@lucide/svelte/icons/wallet';
  import Search from '@lucide/svelte/icons/search';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import CopyButton from '../../components/CopyButton.svelte';
  import type { Unit } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import { formatAmount } from '../../services/amount.ts';
  import Mark from '../../components/Mark.svelte';
  import { assets } from '../home/panels.ts';
  import { describe, displayedAmount, shortName, type Row } from './activity.ts';

  let { entry, name, icon, unit, showParty, sendTo }: {
    sendTo?: (address: string) => void;
    entry: Row; name: string; icon?: string | null; unit: Unit; showParty: (address: string) => void;
  } = $props();
  const { t, settings } = display();
  const received = $derived(entry.direction === 'received');
  const row = $derived(describe(entry));
  const amount = $derived(formatAmount(displayedAmount(entry), true));
  const party = $derived(shortName(entry));
  const referenceLabel = $derived(t(unit === 'ORN' ? 'Order ID' : 'Signature'));
  const initials = $derived(entry.name?.split(/\s+/).slice(0, 2).map(word => word[0]).join('').toUpperCase());
  const feeOnly = $derived(entry.note === 'unstake' || entry.note === 'commission');
</script>

<div class="summary">
  <h3>{received ? '+' : '−'}{amount} <small>{unit}</small></h3>
  {#if entry.finalized !== undefined || entry.confirmed}
    <span><i></i>{t(entry.finalized ? 'Finalized' : 'Confirmed')}</span>
  {/if}
</div>
<div class="recipient">
  {#if initials}<span>{initials}</span>{/if}
  <div>
    <strong>{entry.name || t(row.title)}</strong>
    {#if entry.counterparty}
      <code dir="ltr">{entry.counterparty}</code>
    {:else}
      <p>{t(row.subtitle)}</p>
    {/if}
  </div>
  {#if entry.counterparty}<CopyButton text={entry.counterparty} label={t('Copy address')}/>{/if}
</div>
<dl>
  <div><dt>{t(received ? 'To' : 'From')}</dt><dd>{#if icon}<span aria-hidden="true">{icon}</span>{:else}<Wallet size={15}/>{/if}{name}</dd></div>
  <div><dt>{t('Network')}</dt><dd><Mark unit={unit === 'USDC' ? 'SOL' : unit}/>{unit === 'ORN' ? assets.ORN : assets.SOL}</dd></div>
  <div><dt>{t('Date')}</dt><dd>{new Date(entry.time * 1000).toLocaleString(settings.language, { year: 'numeric', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })}</dd></div>
</dl>
<dl>
  <div><dt>{t(feeOnly ? 'Network fee' : 'Amount')}</dt>
    <dd><CopyButton text={amount.replaceAll(',', '')} label={t('Copy') + ' · ' + amount + ' ' + unit}/>{amount} {unit}</dd>
  </div>
  {#if entry.fee && !feeOnly}
    <div><dt>{t('Network fee')}</dt><dd>{entry.fee} {unit}</dd></div>
  {/if}
  {#if entry.total}
    <div class="sum"><dt>{t('Total')}</dt><dd>{entry.total} {unit}</dd></div>
  {/if}
</dl>
{#if entry.reference}
  <div class="reference">
    <div><p>{referenceLabel}</p><code dir="ltr">{entry.reference}</code></div>
    <CopyButton text={entry.reference} label={t('Copy') + ' · ' + referenceLabel}/>
  </div>
{/if}
{#if entry.counterparty}
  <footer>
    <button onclick={() => showParty(entry.counterparty!)}><Search size={15}/><span>{t('Activity')} · {party}</span></button>
    {#if sendTo && !entry.note && (!entry.kind || entry.kind === 'payment')}
      <button class="send" aria-label={t('Send ORN') + ' · ' + party}
        onclick={() => sendTo?.(entry.counterparty!)}><ArrowUpRight size={15}/>{t('Send')}</button>
    {/if}
  </footer>
{/if}

<style>
  .summary, .summary span, .recipient, .reference, dl div, dd, button, footer { display: flex; gap: 7px; align-items: center; }
  .summary { justify-content: space-between; margin: 6px 0 20px; flex-wrap: wrap; }
  h3 { font-weight: 530; letter-spacing: -.032em; font-size: 26px; line-height: 1.25; }
  h3 small { font-size: 16px; letter-spacing: 0; font-weight: 460; color: var(--dim); }
  .summary span { font-size: 12px; color: var(--quiet); }
  i { width: 7px; height: 7px; border-radius: 50%; background: #38b989; }
  .recipient { gap: 10px; padding-bottom: 24px; font-size: 13px; }
  .recipient span { width: 32px; height: 32px; border-radius: 50%; background: var(--selected); flex: none; display: grid; place-items: center; color: var(--quiet); font-size: 11.5px; font-weight: 550; }
  strong { font-weight: 550; }
  code, p { color: var(--dim); display: block; font-size: 11.5px; margin-top: 3px; }
  code { line-height: 1.55; color: var(--quiet); font-size: 11.5px; letter-spacing: 0; }
  .recipient div, .reference div { min-width: 0; flex: 1; }
  .recipient code { font-size: 11px; max-width: 32ch; word-break: break-all; }
  @media (max-width: 1190px) { .recipient span { display: none; } }
  .recipient div, code, dd { user-select: text; -webkit-user-select: text; }
  footer { justify-content: space-between; }
  .send { flex: none; }
  .reference { gap: 10px; }
  dl, footer, .reference { border-top: 1px solid var(--stroke); padding: 14px 0; }
  dl div { min-height: 34px; font-size: 12.75px; color: var(--dim); justify-content: space-between; }
  dd { color: var(--ink); font-weight: 465; text-align: right; font-variant-numeric: tabular-nums; }
  .sum,.sum dd { font-weight: 560; color: var(--ink); }
  button { min-width: 0; min-height: 32px; font-size: 12.5px; text-align: left; color: var(--quiet); gap: 9px; max-width: 100%; }
  button:hover { color: var(--ink); }
  button span { white-space: nowrap; text-overflow: ellipsis; overflow: hidden; }
</style>
