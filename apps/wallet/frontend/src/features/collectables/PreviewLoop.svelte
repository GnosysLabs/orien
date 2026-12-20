<script module lang="ts">
  // Only URLs, never image data. Let the browser manage its own cache.
  const seen = new Set<string>();
  export const previouslyLoaded = (url: string) => seen.has(url);
</script>

<script lang="ts">
  import { onMount, untrack } from 'svelte';

  // Keyed by the full URL. Releasing the tile or opening the viewer
  // destroys both layers and all work associated with this tile.
  const urls: { full: string; opening: string } = $props();
  const { full, opening } = untrack(() => ({ full: urls.full, opening: urls.opening }));
  const warm = previouslyLoaded(full);
  let closed = false;
  let showOpening = $state(!warm);
  let loadFull = $state(warm);
  let ready = $state(false);
  let retry = $state(0);
  let fallback: ReturnType<typeof setTimeout>;
  let retryTimer: ReturnType<typeof setTimeout>;
  let fade: ReturnType<typeof setTimeout>;

  onMount(() => {
    // A cold tile prioritizes the short loop. If a warm entry was evicted,
    // bring the opening back while the long download finishes.
    fallback = setTimeout(() => {
      if (!ready) {
        if (warm) showOpening = true;
        else loadFull = true;
      }
    }, warm ? 300 : 1500);
    return () => {
      closed = true;
      clearTimeout(fallback);
      clearTimeout(retryTimer);
      clearTimeout(fade);
    };
  });

  function opened() {
    if (closed) return;
    clearTimeout(fallback);
    loadFull = true;
  }

  function loaded() {
    if (closed) return;
    clearTimeout(fallback);
    seen.add(full);
    ready = true;
    if (showOpening) fade = setTimeout(() => { showOpening = false; }, 140);
  }

  function failed() {
    if (closed) return;
    seen.delete(full);
    if (warm) showOpening = true;
    if (!retry) retryTimer = setTimeout(() => { retry = 1; }, 1500);
  }
</script>

{#if showOpening}
  <img class="opening" class:loop={!ready} src={opening} alt="" decoding="async" draggable="false"
    onload={opened} onerror={() => { showOpening = false; opened(); }}/>
{/if}
{#if loadFull}
  {#key retry}
    <img class="full" class:loop={ready} class:blend={showOpening} src={full} alt="" decoding="async"
      fetchpriority={warm ? 'auto' : 'low'} draggable="false" onload={loaded} onerror={failed}/>
  {/key}
{/if}

<style>
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .full { opacity: 0; }
  .full.blend { transition: opacity 120ms ease-out; }
  .full.loop { opacity: 1; }
</style>
