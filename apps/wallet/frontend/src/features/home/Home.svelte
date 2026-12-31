<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import WifiOff from '@lucide/svelte/icons/wifi-off';
  import { observeWallet, type WalletSource, type WalletState } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import { phone } from '../../platform.ts';
  import type { Identity } from '../account/account.svelte.ts';
  import PhoneApp from '../phone/PhoneApp.svelte';
  import Workspace from './Workspace.svelte';

  let { source, banner }: { source: WalletSource; banner?: Snippet<[boolean?, boolean?, Snippet?]> } = $props();
  const { t } = display();
  let wallet = $state.raw<WalletState>({ status: 'loading' });
  let observer: ReturnType<typeof observeWallet> | undefined;
  let identity = $state.raw<Identity>();
  const viewer = $derived(identity?.id);

  onMount(() => {
    observer = observeWallet(source, state => wallet = state);
    void source.controls?.community?.request(null, { kind: 'board' }).then(board => identity = board.you ?? undefined).catch(() => {});
    return () => observer?.dispose();
  });

  export function refresh() { return observer?.refresh(); }
</script>

{#if wallet.status === 'ready'}
  {#key wallet.snapshot.overview.address}
    {#if phone}
      <PhoneApp {viewer} {identity} controls={source.controls} snapshot={wallet.snapshot} {banner} refreshWallet={refresh} />
    {:else}
      <Workspace {viewer} controls={source.controls} snapshot={wallet.snapshot} {banner} refreshWallet={refresh} />
    {/if}
  {/key}
{:else}
  <div class="empty" role="status">
    {@render banner?.()}
    {#if wallet.status === 'loading'}
      {t('Loading…')}
    {:else}
      <WifiOff size={23} />
      {t('Offline')}
      <button class="action" onclick={refresh}>{t('Try again')}</button>
    {/if}
  </div>
{/if}

<style>.empty { height: 100%; }</style>
