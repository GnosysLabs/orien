<script lang="ts">
  import { feed } from './feed.svelte.ts';

  // KLIPY images are fetched by the native side, so the window never has to reach klipy.com itself.
  let { url, class: cls = '', width, height, load }: { url: string; class?: string; width?: number; height?: number; load?: (file: string) => Promise<string> } = $props();
  const f = feed();
  let src = $state('');
  $effect(() => {
    let active = true;
    src = '';
    if (url.startsWith('data:')) src = url;
    else (load ?? f.picture)(url).then(v => { if (active) src = v; }).catch(() => {});
    return () => { active = false; };
  });
</script>

{#if src}<img class={cls} {src} alt="GIF" {width} {height}/>{:else}<span class={cls} style:aspect-ratio={width && height ? width + '/' + height : '16/9'}></span>{/if}

<style>
  span { display: block; background: var(--surface); width: min(100%, 380px); border-radius: 14px; }
</style>
