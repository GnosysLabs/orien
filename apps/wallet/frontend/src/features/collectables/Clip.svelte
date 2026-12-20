<script lang="ts">
  import { onMount } from 'svelte';
  import { localClip } from './clipCache.ts';

  // Only the expanded desktop viewer needs video players.
  let { clip, label, full }: { clip: string; label: string; full: string } = $props();
  let video = $state<HTMLVideoElement>();
  let ready = $state(false);
  let big = $state<HTMLVideoElement>();
  let bigReady = $state(false);

  // The sharp version loads quietly on top of the small one, which keeps playing.
  // It only takes over once it is completely downloaded, so it never stutters.
  function whole() {
    if (bigReady || !big || big.readyState < 2 || !big.duration) return;
    // Only when every second is already downloaded: switching earlier makes it freeze.
    if (waited || (big.buffered.length && big.buffered.end(big.buffered.length - 1) >= big.duration - 0.15)) takeOver();
  }
  let switching = false;
  let waited = false;
  function takeOver() {
    if (!big || switching) return;
    switching = true;
    big.currentTime = video?.currentTime ?? 0;
    void big.play().then(() => { bigReady = true; }).catch(() => { switching = false; });
  }
  let src = $state<string>();
  let bigSrc = $state<string>();
  const still = $derived(clip.replace(/\/small\/(\d+)\.mp4$/, '/$1.jpg'));
  onMount(() => {
    let closed = false;
    void localClip(clip).then(url => { if (!closed) src = url; });
    void localClip(full).then(url => { if (!closed) bigSrc = url; });
    const wait = setTimeout(() => { waited = true; whole(); }, 10000);
    return () => { closed = true; clearTimeout(wait); };
  });
</script>

<div class="clip" role="img" aria-label={label}>
  <img class="still" src={still} alt="" decoding="async" draggable="false"/>
  {#if !bigReady}
    <video bind:this={video} class="dim" {src} class:ready muted loop autoplay playsinline preload="auto" disablepictureinpicture
      onloadeddata={() => { ready = true; }}></video>
    <div class="loading" aria-hidden="true"><span class="ring"></span><span class="ring two"></span><span class="core"></span></div>
  {/if}
  <video bind:this={big} src={bigSrc} class:ready={bigReady} muted loop playsinline preload="auto" disablepictureinpicture
    onprogress={whole} oncanplaythrough={whole} onloadeddata={whole}></video>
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
