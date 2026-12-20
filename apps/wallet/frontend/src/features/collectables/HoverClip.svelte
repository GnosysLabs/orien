<script lang="ts">
  import { onMount } from 'svelte';
  import type { hoverSources } from './hover.ts';
  import PreviewLoop from './PreviewLoop.svelte';

  let { source, fallback }: { source: ReturnType<typeof hoverSources>; fallback?: string } = $props();
  let url = $state<string>();
  let player = $state<HTMLVideoElement>();
  let playing = $state(false);
  let failed = $state(false);

  // One player and one source for the entire hover. No seeking or swapping
  // encodes when a larger file finishes downloading.
  onMount(() => {
    let closed = false;
    let local: string | undefined;
    void source.start().then(data => {
      if (closed) return;
      if (typeof data === 'string') url = data;
      else url = local = URL.createObjectURL(data);
    }).catch(() => { if (!closed) failed = true; });
    return () => {
      closed = true;
      if (player) {
        player.pause();
        player.removeAttribute('src');
        player.load();
      }
      if (local) URL.revokeObjectURL(local);
    };
  });
</script>

{#if failed && fallback}
  <PreviewLoop full={fallback}/>
{:else if url}
  <video bind:this={player} src={url} class:playing muted loop playsinline preload="auto" disablepictureinpicture
    onloadeddata={e => { void e.currentTarget.play().catch(() => { failed = true; }); }}
    onplaying={() => playing = true} onerror={() => { if (!playing) failed = true; }}></video>
{/if}

<style>
  video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; opacity: 0; pointer-events: none; }
  video.playing { opacity: 1; }
</style>
