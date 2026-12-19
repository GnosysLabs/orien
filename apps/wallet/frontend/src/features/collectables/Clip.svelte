<script lang="ts">
  import { onMount } from 'svelte';

  // One collectable: its clip, playing and looping like a GIF, with no still frame.
  // Every card has its video; one that scrolls out of view pauses and picks up again
  // when it returns, so a long grid doesn't decode dozens of videos at once.
  let { clip, label, always = false }: { clip: string; label: string; always?: boolean } = $props();
  let box = $state<HTMLDivElement>();
  let video = $state<HTMLVideoElement>();
  let ready = $state(false);

  function play() { void video?.play().catch(() => {}); }

  onMount(() => {
    if (always || !box) return;
    const watcher = new IntersectionObserver(entries => {
      for (const entry of entries) {
        if (entry.isIntersecting) play(); else video?.pause();
      }
    }, { rootMargin: '240px' });
    watcher.observe(box);
    return () => watcher.disconnect();
  });
</script>

<div class="clip" bind:this={box} role="img" aria-label={label}>
  <video bind:this={video} src={clip} class:ready muted loop autoplay playsinline preload="auto" disablepictureinpicture
    onloadeddata={() => { ready = true; }}></video>
</div>

<style>
  .clip { position: relative; width: 100%; aspect-ratio: 16 / 9; background: #0c0c0c; overflow: hidden; }
  video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; display: block; opacity: 0; transition: opacity .25s ease; }
  video.ready { opacity: 1; }
</style>
