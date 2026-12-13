<script lang="ts">
  import UserAvatar from '../messages/Avatar.svelte';
  import type { Messenger } from '../../services/messages.ts';

  let { name, file, load, size = 40, personal = false }: {
    name: string; file?: string | null; load?: Messenger['picture']; size?: number; personal?: boolean;
  } = $props();
  let src = $state<string>();
  $effect(() => {
    src = undefined;
    if (personal || !file || !load) return;
    let live = true;
    load(file).then(url => { if (live) src = url; }, () => {});
    return () => { live = false; };
  });
  const letter = $derived((name.trim()[0] ?? '?').toUpperCase());
</script>

{#if personal}
  <UserAvatar {name} {file} {load} {size}/>
{:else}
  <span class="face" style:width="{size}px" style:height="{size}px" style:font-size="{Math.round(size * .42)}px">
    {#if src}<img {src} alt=""/>{:else}{letter}{/if}
  </span>
{/if}

<style>
  .face { flex: none; display: grid; place-items: center; border-radius: 50%; overflow: hidden; background: var(--selected); color: var(--quiet); font-weight: 560; }
  img { width: 100%; height: 100%; object-fit: cover; }
</style>
