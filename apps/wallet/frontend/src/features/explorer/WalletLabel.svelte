<script lang="ts">
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { shortAddress } from '../../services/explorer.ts';
  import type { WalletName } from './names.ts';

  let { address, name, compact = false, heading = false }: {
    address: string; name?: WalletName; compact?: boolean; heading?: boolean;
  } = $props();
  const { t } = display();
</script>

<span class="identity" class:compact class:heading title={name ? name.text + ' · ' + address : address}>
  {#if name}
    <strong class:nickname={name.kind === 'nickname'}>
      {#if name.kind !== 'nickname'}<Mark size={heading ? 17 : 13}/>{/if}
      <bdi>{name.text}</bdi>
      {#if name.kind === 'official'}<small>{t('Official')}</small>{/if}
    </strong>
  {:else if heading}
    <strong>{t('Address')}</strong>
  {/if}
  {#if !heading && (!compact || !name)}
    <code>{shortAddress(address)}</code>
  {/if}
</span>

<style>
  .identity { display: flex; flex-direction: column; justify-content: center; min-width: 0; min-height: 34px; gap: 2px; }
  .compact, .heading { min-height: 0; }
  strong { display: flex; gap: 5px; align-items: center; }
  .identity .nickname { color: var(--quiet); font-weight: 450; }
  .heading .nickname { color: var(--ink); font-weight: 520; }
  bdi, code { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .identity strong :global([data-unit]), small { color: var(--accent); }
  .identity strong + code { color: var(--dim); font-size: 11px; line-height: 1.3; }
  small { font-size: 10.5px; }
</style>
