<script lang="ts">
  import { onMount } from 'svelte';
  import Play from '@lucide/svelte/icons/play';
  import { display } from '../../preferences.svelte.ts';
  import { clipUrl, stillUrl, thumbUrl } from './collections.ts';

  // The viewer keys each piece. Only the open piece owns a player.
  let { collection, n, label }: { collection: string; n: number; label: string } = $props();
  const { t } = display();
  let player: HTMLVideoElement;
  let retry = $state(false);
  let timer: ReturnType<typeof setTimeout>;
  let attempt = 0;
  let small = false;
  let closed = false;

  function play() {
    const current = ++attempt;
    retry = false;
    clearTimeout(timer);
    // A WebView can leave play() pending without firing an error.
    timer = setTimeout(fallback, 8000);
    player.muted = true;
    player.playsInline = true;
    void player.play().catch(() => {
      if (current !== attempt || closed) return;
      if (player.error) return fallback();
      // Autoplay was refused. The next call comes directly from a tap.
      clearTimeout(timer);
      retry = true;
    });
  }

  function fallback() {
    if (closed) return;
    clearTimeout(timer);
    if (small) { retry = true; return; }
    small = true;
    player.src = thumbUrl(collection, n);
    play();
  }

  function resume() {
    if (player.error || !player.paused) player.load();
    play();
  }

  onMount(() => {
    player.src = clipUrl(collection, n);
    play();
    return () => {
      closed = true;
      clearTimeout(timer);
      player.pause();
      player.removeAttribute('src');
      player.load();
    };
  });
</script>

<div class="player">
  <video bind:this={player} aria-label={label} poster={stillUrl(collection, n)}
    muted loop playsinline preload="auto" disablepictureinpicture
    onplaying={() => { clearTimeout(timer); retry = false; }}
    onpause={() => { if (!closed && player.paused && !player.error) { clearTimeout(timer); retry = true; } }}
    onerror={fallback}></video>
  {#if retry}
    <button type="button" aria-label={t('Try again')} onclick={resume}><Play size={26} fill="currentColor"/></button>
  {/if}
</div>

<style>
  .player { position: relative; aspect-ratio: 16 / 9; background: #0c0c0c; }
  video { display: block; width: 100%; height: 100%; object-fit: cover; }
  button {
    position: absolute; top: 50%; left: 50%; transform: translate(-50%, -50%); display: grid; place-items: center;
    width: 56px; height: 56px; border: 1px solid #ffffff50; border-radius: 50%; padding: 0 0 0 3px; background: #000a; color: white;
  }
</style>
