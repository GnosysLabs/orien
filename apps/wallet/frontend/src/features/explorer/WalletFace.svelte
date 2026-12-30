<script module lang="ts">
  import { createContext } from 'svelte';
  import { Avatar as DiceBear, Style } from '../../../../ui/vendor/dicebear/index.js';
  import identicon from '../../../../ui/vendor/identicon.js';

  const [pictureLoader, setPictureLoader] = createContext<(file: string) => Promise<string>>();
  export { setPictureLoader };

  // Same local DiceBear style and lowercase address seed as the web Explorer.
  const style = new Style(identicon);
</script>

<script lang="ts">
  import Wallet from '@lucide/svelte/icons/wallet';
  import Avatar from '../messages/Avatar.svelte';
  import type { WalletName } from './names.ts';

  let { address, name, size = 32 }: { address: string; name?: WalletName; size?: number } = $props();
  const load = pictureLoader();
</script>

{#if name?.kind === 'network'}
  <Avatar name={name.owner} file={name.picture} {load} {size}/>
{:else if name?.kind === 'validator'}
  <Avatar name={name.text} file={name.picture} {load} {size} look={null}/>
{:else if name?.kind === 'official'}
  <Avatar name={name.text} kind="room" {size}/>
{:else}
  <span aria-hidden="true" style:width={size + 'px'} style:height={size + 'px'}>
    {#if name?.kind === 'nickname'}
      <img alt="" src={new DiceBear(style, { seed: address.toLowerCase() }).toDataUri()}/>
    {:else}
      <Wallet size={size / 2}/>
    {/if}
  </span>
{/if}

<style>
  span {
    flex: none; display: grid; place-items: center; border-radius: 50%;
    background: var(--surface); border: 1px solid var(--stroke); color: var(--dim);
  }
  img { display: block; width: 64%; height: 64%; }
</style>
