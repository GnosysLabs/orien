<script lang="ts">
  import Wallet from '@lucide/svelte/icons/wallet';
  import type { Recipient } from '../../services/payments.ts';
  import { useProfiles } from '../activity/profiles.ts';
  import Avatar from '../messages/Avatar.svelte';

  let { person, size = 24 }: { person: Recipient; size?: number } = $props();
  const profiles = useProfiles();
</script>

{#if person.source === 'own'}
  <span aria-hidden="true" style:width={size + 'px'} style:height={size + 'px'} style:font-size={size * 0.6 + 'px'}>
    {#if person.icon}{person.icon}{:else}<Wallet size={size * 0.6}/>{/if}
  </span>
{:else}
  <Avatar {...profiles().avatar(person.address, person.name, person.picture)} {size}/>
{/if}

<style>
  span { flex: none; display: grid; place-items: center; border-radius: 50%; background: var(--selected); }
</style>
