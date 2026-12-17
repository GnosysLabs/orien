<script lang="ts">
  import X from '@lucide/svelte/icons/x';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import { phone } from '../../platform.ts';
  import type { ActivityProfiles } from '../activity/profiles.ts';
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

  let { profiles, transfer, panel, snapshot, unit, rows, selected, select, showParty, close,
    payments, recipient, sendTo, showReceipt, refreshWallet, sending = $bindable() }: {
    transfer?: { unit: string; body: import('svelte').Snippet } | null;
    payments?: Payments; recipient: string; sending: boolean; sendTo?: (address: string) => void;
    showReceipt: (reference: string, address: string) => void;
    refreshWallet: () => Promise<void> | undefined;
    profiles: ActivityProfiles; panel: Panel; snapshot: Snapshot; unit: Unit; rows: Row[]; selected?: Row;
    select: (row: Row) => void; showParty: (address: string) => void; close: () => void;
  } = $props();

  const { t, settings } = display();
  const name = $derived(snapshot.walletName || t('Your wallet'));
  const icon = $derived(snapshot.wallets?.find(w => w.address === snapshot.overview.address)?.icon);
  const heading = $derived.by(() => {
    if (transfer) return t(panel) + ' ' + transfer.unit;
    if (panel === 'Receive') return t('Receive') + ' ' + unit;
    if (panel === 'Send') return t('Send') + ' ' + unit;
    if (panel === 'Payment details' && selected?.name) {
      if (selected.kind === 'claim') return t('Locked payment');
      if (selected.note || selected.kind === 'fees') return t(describe(selected).title);
    }
    return t(panel);
  });
  const subset = $derived(panel === 'Staking' ? rows.filter(entry => matches(entry, 'Staking')).slice(0, 12) : []);
</script>

<aside aria-label={t(panel)}>
  {#if phone}
    <!-- On the iPhone the pane is a screen of its own: Back on the leading edge. -->
    <header class="bar" data-sticky-header>
      <button class="icon back" aria-label={t('Back')} disabled={sending} onclick={close}><ChevronLeft size={20}/></button>
      <h2>{heading}</h2>
    </header>
  {:else}
    <header>
      <h2>{heading}</h2>
      <button class="icon" aria-label={t('Close')} disabled={sending} onclick={close}><X size={16}/></button>
    </header>
  {/if}
  {#if panel === 'Settings'}
    <Appearance/>
  {:else if settings.hidden}
    <div class="empty"><button class="action" onclick={() => settings.hidden = false}>{t('Show balance')}</button></div>
  {:else if transfer}
    {@render transfer.body()}
  {:else if panel === 'Send' && payments && snapshot.payment}
    {#key snapshot.overview.address + unit}
      {#if unit === 'ORN'}
        <Send {snapshot} paymentState={snapshot.payment} {payments} {recipient} {showReceipt} {close} {refreshWallet} bind:sending/>
      {:else if payments.transfers}
        <TokenSend {snapshot} {unit} {payments} transfers={payments.transfers} {recipient} {close} {refreshWallet} bind:sending/>
      {/if}
    {/key}
  {:else if panel === 'Receive'}
    {#key snapshot.overview.address + unit + snapshot.solanaAddress}
      <Receive {unit} {name} {icon} setup={unit !== 'ORN' && payments?.transfers ? async () => {
        const owner = snapshot.overview.address;
        await payments!.transfers!.setup(owner);
        if (snapshot.overview.address === owner) await refreshWallet();
      } : undefined} address={unit === 'ORN' ? snapshot.overview.address : snapshot.solanaAddress}/>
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
      <Contacts {profiles} {snapshot} {payments} {refreshWallet} {unit} {showParty} {sendTo}/>
    {/key}
  {:else}
    {#if panel === 'Staking' && snapshot.overview.staked}
      <h3>{snapshot.overview.staked} {t('ORN staked')}</h3>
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
  aside { min-width: 0; overflow-y: auto; height: 100%; background: var(--panel); border-left: 1px solid var(--stroke); --gutter: 24px; padding: 0 var(--gutter); }
  header, h3, .line { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  header { min-height: 63px; margin-right: -7px; }
  /* Same bar as every other iPhone screen: 50pt, line edge to edge, sticky. */
  .bar { z-index: 2; min-height: 50px; justify-content: start; gap: 6px; margin: 0 calc(var(--gutter) * -1) 10px;
    padding: 0 var(--gutter) 0 calc(var(--gutter) - 12px); border-bottom: 1px solid var(--stroke); }
  .bar h2 { font-size: 1.0625rem; font-weight: 600; letter-spacing: -.02em; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .back { color: var(--ink); }
  h2 { font-size: 13px; font-weight: 565; letter-spacing: -.018em; }
  h3 { font-weight: 520; font-size: 16px; margin-bottom: 14px; justify-content: start; }
  .line { min-height: 45px; padding: 8px 0; font-size: 13px; width: 100%; text-align: left; border-bottom: 1px solid var(--stroke); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); width: calc(100% + var(--gutter, 0px) * 2); }
  .line:hover { background: var(--surface); }
  .line span + span { text-align: right; }
  p, small, code { color: var(--dim); font-size: 12px; margin: 4px 0; display: block; }
  code { color: var(--ink); margin: 8px 0 20px; user-select: text; -webkit-user-select: text; }
</style>
