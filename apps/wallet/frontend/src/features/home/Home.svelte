<script lang="ts">
  import { onMount } from 'svelte';
  import WifiOff from '@lucide/svelte/icons/wifi-off';
  import { observeWallet, type WalletSource, type WalletState } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import Activity from '../activity/Activity.svelte';
  import BalanceCard from './BalanceCard.svelte';
  import Network from './Network.svelte';

  let { source }: { source: WalletSource } = $props();
  const { t } = display();
  let wallet = $state.raw<WalletState>({ status: 'loading' });
  let observer: ReturnType<typeof observeWallet> | undefined;

  onMount(() => {
    observer = observeWallet(source, state => wallet = state);
    return () => observer?.dispose();
  });

  export function refresh() {
    return observer?.refresh();
  }
</script>

{#if wallet.status === 'ready'}
  <div class="home">
    <aside>
      <BalanceCard overview={wallet.snapshot.overview} />
      <Network overview={wallet.snapshot.overview} />
    </aside>
    <Activity entries={wallet.snapshot.entries} />
  </div>
{:else}
  <div class="notice" role="status">
    {#if wallet.status === 'loading'}
      {t('Loading…')}
    {:else}
      <WifiOff size={23} />
      {t('Offline')}
      <button class="pill" onclick={refresh}>{t('Try again')}</button>
    {/if}
  </div>
{/if}

<style>
  .home { display: grid; grid-template-columns: 40% minmax(0, 1fr); gap: 30px; align-items: start; }
  aside { display: grid; gap: 16px; min-width: 0; grid-template-columns: minmax(0, 1fr); position: sticky; top: 24px; }
  .notice { min-height: 340px; display: grid; place-content: center; justify-items: center; gap: 16px; color: var(--dim); }
  @media (max-width: 950px) { .home { gap: 20px; } }
  @media (max-width: 740px) {
    .home { grid-template-columns: minmax(0, 1fr); gap: 24px; }
    aside { gap: 12px; position: static; }
  }
  @media (max-height: 510px) { aside { position: static; } }
</style>
