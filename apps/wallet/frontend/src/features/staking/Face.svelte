<script lang="ts" module>
  // Pictures already fetched this session, so a card that is drawn again (a
  // return visit, a refresh, the list arriving) shows its picture at once
  // instead of dropping back to the letter while it loads again.
  const seen = new Map<string, string>();
  function keep(file: string, url: string) {
    if (seen.size >= 96 && !seen.has(file)) seen.delete(seen.keys().next().value!);
    seen.set(file, url);
  }
</script>

<script lang="ts">
  import UserAvatar from '../messages/Avatar.svelte';
  import type { Messenger } from '../../services/messages.ts';

  let { name, file, load, size = 40, personal = false }: {
    name: string; file?: string | null; load?: Messenger['picture']; size?: number; personal?: boolean;
  } = $props();
  let loaded = $state<{ file: string; url: string }>();
  const src = $derived(file ? (loaded?.file === file ? loaded.url : seen.get(file)) : undefined);
  $effect(() => {
    const wanted = file;
    if (!wanted || !load || seen.has(wanted)) return;
    let live = true;
    load(wanted).then(url => { keep(wanted, url); if (live) loaded = { file: wanted, url }; }, () => {});
    return () => { live = false; };
  });
  const letter = $derived((name.trim()[0] ?? '?').toUpperCase());
</script>

{#if personal && !src}
  <UserAvatar {name} {file} {load} {size} look={null}/>
{:else}
  <span class="face" style:width="{size}px" style:height="{size}px" style:font-size="{Math.round(size * .42)}px">
    {#if src}<img {src} alt=""/>{:else}{letter}{/if}
  </span>
{/if}

<style>
  .face { flex: none; display: grid; place-items: center; border-radius: 50%; overflow: hidden; background: var(--selected); color: var(--quiet); font-weight: 560; }
  img { width: 100%; height: 100%; object-fit: cover; }
</style>
