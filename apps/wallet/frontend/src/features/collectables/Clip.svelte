<script lang="ts">
  import { onMount } from 'svelte';
  import { join, touch } from './playing.ts';
  import { localClip } from './clipCache.ts';

  // One collectable: its clip, looping like a GIF. A card fetches its video only when
  // near the screen and lets go when far away; only the few cards most in view play
  // (see playing.ts), the rest wait on their first frame, so a long grid stays smooth.
  let { clip, label, always = false, hold = false, full }: { clip: string; label: string; always?: boolean; hold?: boolean; full?: string } = $props();
  let box = $state<HTMLDivElement>();
  let video = $state<HTMLVideoElement>();
  let ready = $state(false);
  let big = $state<HTMLVideoElement>();
  let bigReady = $state(false);

  // The sharp version loads quietly on top of the small one, which keeps playing.
  // It only takes over once it is completely downloaded, so it never stutters.
  function whole() {
    if (bigReady || !big || !big.duration || !big.buffered.length) return;
    // Only when every second is already downloaded: switching earlier makes it freeze.
    if (big.buffered.end(big.buffered.length - 1) >= big.duration - 0.15) takeOver();
  }
  function takeOver() {
    if (!big) return;
    big.currentTime = video?.currentTime ?? 0;
    void big.play().catch(() => {});
    bigReady = true;
    video?.pause();
  }
  // Backstop: if the download is slow or never reports as whole, take over after 10 s.
  onMount(() => {
    if (!full) return;
    const wait = setTimeout(() => { if (!bigReady) takeOver(); }, 10000);
    return () => clearTimeout(wait);
  });
  let near = $state(false);
  let src = $state<string>();
  let bigSrc = $state<string>();
  $effect(() => {
    if (!(near || always) || !live) { src = undefined; ready = false; return; }
    const wanted = clip;
    void localClip(wanted).then(url => { if (wanted === clip) src = url; });
  });
  $effect(() => {
    if (!full) return;
    const wanted = full;
    void localClip(wanted).then(url => { if (wanted === full) bigSrc = url; });
  });
  let turn = $state(false);
  // Each piece's still (the same name as its clip, a small JPEG next to the folders), shown
  // at once so a card is never an empty box while its video comes.
  const still = $derived(clip.replace(/\/(small|large)\/(\d+)\.mp4$/, '/$2.jpg'));

  // On a phone a card in a grid is only its still until it is one of the two that play:
  // every <video> holds memory and a layer even when paused, and a grid full of them is
  // what blacks out an iPhone while scrolling. Off its turn the element goes entirely.
  const live = $derived(always || !touch || turn);

  function play() { if (!hold) void video?.play().catch(() => {}); }

  // While the big view is open the grid behind it stands still, so the one clip you
  // are watching has the whole decoder to itself.
  $effect(() => { if (hold || (!always && !turn)) video?.pause(); else if ((near || always) && src) play(); });

  onMount(() => {
    if (always || !box) return;
    const slot = join(on => { turn = on; });
    // Loads when close to the screen; lets go again when far away, to free memory.
    const near_ = new IntersectionObserver(entries => {
      for (const entry of entries) near = entry.isIntersecting;
    }, { rootMargin: '600px' });
    const seen = new IntersectionObserver(entries => {
      for (const entry of entries) slot.seen(entry.intersectionRatio);
    }, { threshold: [0, .1, .25, .5, .75, 1] });
    near_.observe(box);
    seen.observe(box);
    return () => { near_.disconnect(); seen.disconnect(); slot.leave(); };
  });
</script>

<div class="clip" bind:this={box} role="img" aria-label={label}>
  {#if still !== clip}<img class="still" src={still} alt="" loading={always ? "eager" : "lazy"} decoding="async" draggable="false"/>{/if}
  {#if live}
    <video bind:this={video} class:dim={full && !bigReady} {src} class:ready muted loop playsinline preload="auto" disablepictureinpicture
      onloadeddata={() => { ready = true; }}></video>
  {/if}
  {#if full && !bigReady}
    <div class="loading" aria-hidden="true"><span class="ring"></span><span class="ring two"></span><span class="core"></span></div>
  {/if}
  {#if full}
    <video bind:this={big} src={bigSrc} class:ready={bigReady} muted loop autoplay playsinline preload="auto" disablepictureinpicture
      onprogress={whole} oncanplaythrough={whole} onloadeddata={whole}></video>
  {/if}
</div>

<style>
  .clip { position: relative; width: 100%; aspect-ratio: 16 / 9; background: #0c0c0c; overflow: hidden; }
  .still { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; display: block; }
  video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; display: block; opacity: 0; transition: opacity .25s ease; }
  video.ready { opacity: 1; }
  video.dim { filter: blur(14px) brightness(.55) saturate(1.2); transform: scale(1.06); }
  .loading { position: absolute; inset: 0; display: grid; place-items: center; z-index: 2; pointer-events: none; }
  .ring, .core { grid-area: 1 / 1; border-radius: 50%; }
  .ring { width: 54px; height: 54px; border: 2px solid transparent; border-top-color: #fff; border-right-color: rgba(255, 255, 255, .35);
    animation: spin 1s cubic-bezier(.5, .1, .5, .9) infinite; filter: drop-shadow(0 0 8px rgba(255, 255, 255, .7)); }
  .ring.two { width: 36px; height: 36px; border-top-color: transparent; border-bottom-color: #fff; border-left-color: rgba(255, 255, 255, .35);
    animation-duration: 1.4s; animation-direction: reverse; }
  .core { width: 10px; height: 10px; background: #fff; box-shadow: 0 0 18px 4px rgba(255, 255, 255, .8); animation: pulse 1.2s ease-in-out infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes pulse { 0%, 100% { transform: scale(.7); opacity: .6; } 50% { transform: scale(1.2); opacity: 1; } }
  @media (prefers-reduced-motion: reduce) { .ring, .core { animation-duration: 3s; } }
</style>
