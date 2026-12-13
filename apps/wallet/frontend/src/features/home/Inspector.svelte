<script lang="ts">
  import X from '@lucide/svelte/icons/x';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import type { Snapshot, Unit } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import Appearance from '../../components/Appearance.svelte';
  import Mark from '../../components/Mark.svelte';
  import Network from './Network.svelte';
  import Receive from './Receive.svelte';
  import PaymentDetails from '../activity/PaymentDetails.svelte';
  import { describe, displayedAmount, shortName, type Row } from '../activity/activity.ts';
  import type { Panel } from './panels.ts';

  let { panel, snapshot, unit, rows, selected, select, search, close }: {
    panel: Panel; snapshot: Snapshot; unit: Unit; rows: Row[]; selected?: Row;
    select: (row: Row) => void; search: (term: string) => void; close: () => void;
  } = $props();

  const { t, settings } = display();
  const name = $derived(snapshot.walletName || t('Your wallet'));
  const parties = $derived([...new Set(rows.map(r => r.name || r.counterparty).filter((s): s is string => !!s))]);
  const subset = $derived(rows.filter(entry => {
    switch (panel) {
      case 'Staking': return entry.kind === 'fees' || entry.kind === 'unstaked' || entry.note !== null;
      case 'Mining': return entry.kind === 'mining';
      case 'Notifications': return entry.direction === 'received' && entry.kind === 'payment';
      default: return false;
    }
  }).slice(0, 12));
</script>

<aside aria-label={t(panel)}>
  <header>
    <h2>{panel === 'Receive' ? t('Receive') + ' ' + unit : t(panel)}</h2>
    <button class="icon" aria-label={t('Close')} onclick={close}><X size={16}/></button>
  </header>
  {#if panel === 'Settings'}
    <Appearance/>
  {:else if panel === 'Explorer'}
    <Network overview={snapshot.overview}/>
  {:else if settings.hidden}
    <div class="empty"><button class="action" onclick={() => settings.hidden = false}>{t('Show balance')}</button></div>
  {:else if panel === 'Receive'}
    {#key unit === 'ORN' ? snapshot.overview.address : unit + snapshot.solanaAddress}
      <Receive {unit} {name} address={unit === 'ORN' ? snapshot.overview.address : snapshot.solanaAddress}/>
    {/key}
  {:else if panel === 'Your wallet'}
    <h3><Mark size={20}/>{name}</h3>
    <p>{t('Address')}</p><code>{snapshot.overview.address}</code>
    <Network overview={snapshot.overview}/>
  {:else if panel === 'Payment details' && selected}
    {#key selected.key}
      <PaymentDetails entry={selected} {unit} {name} {search}/>
    {/key}
  {:else if panel === 'Contacts'}
    <p>{t('Recents')}</p>
    {#each parties as party}
      <button class="line" onclick={() => search(party)}>{party}<ChevronRight size={14}/></button>
    {:else}
      <p>{t('No results')}</p>
    {/each}
  {:else}
    {#if panel === 'Staking' && snapshot.overview.staked}
      <h3>{snapshot.overview.staked} {t('ORN staked')}</h3>
    {:else if panel === 'Mining' && snapshot.hashrate}
      <h3>{snapshot.hashrate}</h3>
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
