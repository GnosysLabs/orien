<script lang="ts">
  import { useProfiles } from '../activity/profiles.ts';
  import { sender } from '../../services/payments.ts';
  import Wallet from '@lucide/svelte/icons/wallet';
  import { display } from '../../preferences.svelte.ts';
  import type { Snapshot, Unit } from '../../services/wallet.ts';

  let { snapshot, unit, receipt }: { snapshot: Snapshot; unit: Unit; receipt: boolean } = $props();
  const { t } = display();
  const profiles = useProfiles();
  $effect(() => {
    const address = sender(snapshot, unit);
    if (address && !receipt) profiles().lookupPeople([address]);
  });
  const icon = $derived(snapshot.wallets?.find(w => w.address === snapshot.overview.address)?.icon);
  const balance = $derived(unit === 'ORN' ? snapshot.overview.balance : snapshot.otherAssets?.find(a => a.unit === unit)?.balance);
</script>

{#if snapshot.payment?.approval === 'preview'}<p>Preview only. No {unit} will move.</p>{/if}
<div><span>{t('From')}</span><strong>{#if icon}<span aria-hidden="true">{icon}</span>{:else}<Wallet size={14}/>{/if}{snapshot.walletName || t('Your wallet')}</strong></div>
{#if unit !== 'ORN'}
  <div><span>{t('Network')}</span><strong>Solana · {unit}</strong></div>
{/if}
{#if !receipt}
  <div><span>{t('Available balance')}</span><strong>{balance ?? '—'} {unit}</strong></div>
{/if}

<style>
  div, strong { display: flex; align-items: center; gap: 8px; }
  div { min-height: 32px; justify-content: space-between; }
  span { flex: none; }
  strong { color: var(--ink); font-weight: 490; text-align: right; }
  p { border-bottom: 1px solid var(--stroke); margin: 0 calc(var(--gutter, 0px) * -1) 10px; padding: 0 var(--gutter, 0px) 12px; line-height: 1.55; }
</style>
