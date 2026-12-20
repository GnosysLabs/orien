<script module lang="ts">
  // Only URLs, never image data. Let the browser manage its own cache.
  const seen = new Set<string>();
  export const previouslyLoaded = (url: string) => seen.has(url);
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';

  // One animation per tile. Keep the still underneath until the complete
  // loop loads so there is no short repeat or mid-playback source change.
  const props: { full: string } = $props();
  const full = untrack(() => props.full);
  let closed = false;
  let ready = $state(false);
  let retry = $state(false);
  let retryTimer: ReturnType<typeof setTimeout>;

  onDestroy(() => {
    closed = true;
    clearTimeout(retryTimer);
  });

  function loaded() {
    if (closed) return;
    seen.add(full);
    ready = true;
  }

  function failed() {
    if (closed) return;
    seen.delete(full);
    if (!retry) retryTimer = setTimeout(() => { retry = true; }, 1500);
  }
</script>

{#key retry}
  <img class="full" class:loop={ready} src={full} alt="" decoding="async"
    draggable="false" onload={loaded} onerror={failed}/>
{/key}

<style>
  .full { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; opacity: 0; transition: opacity 100ms ease-out; }
  .full.loop { opacity: 1; }
</style>
