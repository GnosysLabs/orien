<script lang="ts">
  import X from '@lucide/svelte/icons/x';
  import { useMessages } from '../messages/mailbox.svelte.ts';
  import Contacts from './Contacts.svelte';
  import type { Snapshot, Unit } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import Appearance from '../../components/Appearance.svelte';
  import Mark from '../../components/Mark.svelte';
  import Network from './Network.svelte';
  import Receive from './Receive.svelte';
  import Send from '../send/Send.svelte';
  import TokenSend from '../send/TokenSend.svelte';
  import type { Payments } from '../../services/payments.ts';
  import PaymentDetails from '../activity/PaymentDetails.svelte';
  import { describe, displayedAmount, matches, shortName, type Row } from '../activity/activity.ts';
  import type { Panel } from './panels.ts';

  let { panel, snapshot, unit, rows, selected, select, showParty, close,
    payments, recipient, sendTo, showReceipt, refreshWallet, sending = $bindable() }: {
    payments?: Payments; recipient: string; sending: boolean; sendTo?: (address: string) => void;
    showReceipt: (reference: string, address: string) => void;
    refreshWallet: () => Promise<void> | undefined;
    panel: Panel; snapshot: Snapshot; unit: Unit; rows: Row[]; selected?: Row;
    select: (row: Row) => void; showParty: (address: string) => void; close: () => void;
  } = $props();

  const messages = useMessages();
  const { t, settings } = display();
  const name = $derived(snapshot.walletName || t('Your wallet'));
  const icon = $derived(snapshot.wallets?.find(w => w.address === snapshot.overview.address)?.icon);
  const heading = $derived.by(() => {
    if (panel === 'Receive') return t('Receive') + ' ' + unit;
    if (panel === 'Send') return t('Send') + ' ' + unit;
    if (panel === 'Payment details' && selected?.name) {
      if (selected.kind === 'claim') return t('Locked payment');
      if (selected.note || selected.kind === 'fees') return t(describe(selected).title);
    }
    return t(panel);
  });
  const subset = $derived(rows.filter(entry => {
    switch (panel) {
      case 'Staking': return matches(entry, panel);
      case 'Notifications': return entry.direction === 'received' && entry.kind === 'payment';
      default: return false;
    }
  }).slice(0, 12));
</script>

<aside aria-label={t(panel)}>
  <header>
    <h2>{heading}</h2>
    <button class="icon" aria-label={t('Close')} disabled={sending} onclick={close}><X size={16}/></button>
  </header>
  {#if panel === 'Settings'}
    <Appearance/>
  {:else if settings.hidden}
    <div class="empty"><button class="action" onclick={() => settings.hidden = false}>{t('Show balance')}</button></div>
  {:else if panel === 'Send' && payments && snapshot.payment}
    {#key snapshot.overview.address + unit}
      {#if unit === 'ORN'}
        <Send {snapshot} paymentState={snapshot.payment} {payments} {recipient} {showReceipt} {close} {refreshWallet} bind:sending/>
      {:else if payments.transfers}
        <TokenSend {snapshot} {unit} {payments} transfers={payments.transfers} {recipient} {close} {refreshWallet} bind:sending/>
      {/if}
    {/key}
  {:else if panel === 'Receive'}
    {#key unit === 'ORN' ? snapshot.overview.address : unit + snapshot.solanaAddress}
      <Receive {unit} {name} {icon} address={unit === 'ORN' ? snapshot.overview.address : snapshot.solanaAddress}/>
    {/key}
  {:else if panel === 'Your wallet'}
    <h3>{#if icon}<span aria-hidden="true">{icon}</span>{:else}<Mark size={20}/>{/if}{name}</h3>
    <p>{t('Address')}</p><code>{snapshot.overview.address}</code>
    <Network overview={snapshot.overview}/>
  {:else if panel === 'Payment details' && selected}
    {#key selected.key}
      <PaymentDetails entry={selected} {unit} {name} {icon} {showParty} {sendTo}/>
    {/key}
  {:else if panel === 'Contacts'}
    {#key unit}
      <Contacts {snapshot} {payments} {refreshWallet} {unit} {showParty} {sendTo}/>
    {/key}
  {:else}
    {#if panel === 'Staking' && snapshot.overview.staked}
      <h3>{snapshot.overview.staked} {t('ORN staked')}</h3>
    {/if}
    {#if panel === 'Notifications' && messages.mailbox.unread}
      <button class="line" onclick={() => messages.open(messages.mailbox.latest ?? { room: 0 })}>{t('Messages')}<small>{t('Unread')}</small></button>
    {/if}
    <p>{t('Recents')}</p>
    {#each subset as row (row.key)}
      <button class="line" onclick={() => select(row)}>
        <span>{shortName(row) || t(describe(row).title)}<small>{new Date(row.time * 1000).toLocaleString(settings.language)}</small></span>
        <span>{displayedAmount(row)} {unit}</span>
      </button>
    {:else}
      <p>{t('No results')}</p>
    {/each}
  {/if}
</aside>

<style>
  aside { min-width: 0; overflow-y: auto; height: 100%; background: var(--panel); border-left: 1px solid var(--stroke); padding: 0 24px; }
  header, h3, .line { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  header { min-height: 63px; margin-right: -7px; }
  h2 { font-size: 13px; font-weight: 565; letter-spacing: -.018em; }
  h3 { font-weight: 520; font-size: 16px; margin-bottom: 14px; justify-content: start; }
  .line { min-height: 45px; padding: 8px 0; font-size: 13px; width: 100%; text-align: left; border-bottom: 1px solid var(--stroke); }
  .line:hover { background: var(--surface); }
  .line span + span { text-align: right; }
  p, small, code { color: var(--dim); font-size: 12px; margin: 4px 0; display: block; }
  code { color: var(--ink); margin: 8px 0 20px; user-select: text; -webkit-user-select: text; }
</style>
