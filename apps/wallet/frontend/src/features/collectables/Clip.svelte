<script lang="ts">
  import { onMount } from 'svelte';

  // One collectable: its still frame always, and the clip only while it is on screen
  // (or always, when `always` is set, as in the large view). Clips are muted and loop,
  // so they behave like a GIF. People who ask for less motion get the still frame.
  let { clip, still, label, always = false }: { clip: string; still: string; label: string; always?: boolean } = $props();
  let box = $state<HTMLDivElement>();
  let seen = $state(false);
  let playing = $state(false);
  let still_only = $state(false);
  const live = $derived((always || seen) && !still_only);

  onMount(() => {
    still_only = matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (always || !box) return;
    const watcher = new IntersectionObserver(entries => {
      for (const entry of entries) seen = entry.isIntersecting;
    }, { threshold: 0.5 });
    watcher.observe(box);
    return () => watcher.disconnect();
  });
  $effect(() => { if (!live) playing = false; });
</script>

<div class="clip" bind:this={box}>
  <img src={still} alt={label} loading="lazy" draggable="false"/>
  {#if live}
    <video src={clip} class:playing muted loop autoplay playsinline preload="auto" aria-hidden="true"
      onplaying={() => playing = true}></video>
  {/if}
</div>

<style>
  .clip { position: relative; width: 100%; aspect-ratio: 16 / 9; background: #0c0c0c; overflow: hidden; }
  img, video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; display: block; }
  video { opacity: 0; transition: opacity .25s ease; }
  video.playing { opacity: 1; }
</style>
