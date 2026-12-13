<script lang="ts">
  import type { Messenger } from '../../services/messages.ts';

  let { name, file, load, size = 40 }: { name: string; file?: string | null; load?: Messenger['picture']; size?: number } = $props();
  let src = $state<string>();
  $effect(() => {
    src = undefined;
    if (!file || !load) return;
    let live = true;
    load(file).then(url => { if (live) src = url; }, () => {});
    return () => { live = false; };
  });
  const letter = $derived((name.trim()[0] ?? '?').toUpperCase());
</script>

<span class="face" style:width="{size}px" style:height="{size}px" style:font-size="{Math.round(size * .42)}px">
  {#if src}<img {src} alt=""/>{:else}{letter}{/if}
</span>

<style>
  .face { flex: none; display: grid; place-items: center; border-radius: 50%; overflow: hidden; background: var(--selected); color: var(--quiet); font-weight: 560; }
  img { width: 100%; height: 100%; object-fit: cover; }
</style>
