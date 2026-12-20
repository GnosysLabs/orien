<script module lang="ts">
  // Only URLs, never image data. Let the browser manage its own cache.
  const seen = new Set<string>();
  export const previouslyLoaded = (url: string) => seen.has(url);
</script>

<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { localClip } from './clipCache.ts';

  // One animation per tile. Keep the still underneath until the complete
  // loop loads so there is no short repeat or mid-playback source change.
  const props: { full: string; video?: string } = $props();
  const video = untrack(() => props.video);
  let source = $state<string>();
  let useImage = $state(!video);
  const full = untrack(() => props.full);
  let closed = false;
  let ready = $state(false);
  let retry = $state(false);
  let retryTimer: ReturnType<typeof setTimeout>;

  onMount(() => {
    // Cached animated images resume midway in WebKit. A fresh video
    // element starts at zero, even when it reuses the viewer's local file.
    if (video) {
      void localClip(video).then(url => { if (!closed) source = url; });
    }
    return () => {
      closed = true;
      clearTimeout(retryTimer);
    };
  });

  function fallback() {
    if (closed) return;
    ready = false;
    useImage = true;
  }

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

{#if useImage}
  {#key retry}
    <img class="full" class:loop={ready} src={full} alt="" decoding="async"
      draggable="false" onload={loaded} onerror={failed}/>
  {/key}
{:else if source}
  <video class="full" class:loop={ready} src={source} muted loop playsinline preload="auto" disablepictureinpicture
    onloadeddata={e => { void e.currentTarget.play().catch(fallback); }} onplaying={loaded} onerror={fallback}></video>
{/if}

<style>
  .full { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; opacity: 0; transition: opacity 100ms ease-out; }
  .full.loop { opacity: 1; }
</style>
