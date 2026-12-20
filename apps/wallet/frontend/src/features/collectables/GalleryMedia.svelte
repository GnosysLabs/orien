<script module lang="ts">
  // A profile and its viewer can live in different Svelte roots on the phone.
  let viewers = $state(0);

  // Share one frame budget across the gallery and profile roots. Leave a
  // frame for the posters to paint before starting animated image decoders.
  const waiting = new Set<() => void>();
  const perFrame = 3;
  let frame: number | undefined;

  function startBatch() {
    let started = 0;
    for (const start of waiting) {
      waiting.delete(start);
      start();
      if (++started === perFrame) break;
    }
    frame = waiting.size ? requestAnimationFrame(startBatch) : undefined;
  }

  function queuePreview(start: () => void) {
    waiting.add(start);
    frame ??= requestAnimationFrame(() => { frame = requestAnimationFrame(startBatch); });
    return () => {
      waiting.delete(start);
      if (!waiting.size && frame !== undefined) {
        cancelAnimationFrame(frame);
        frame = undefined;
      }
    };
  }
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import { phone } from '../../platform.ts';
  import Clip from './Clip.svelte';
  import PhoneClip from './PhoneClip.svelte';
  import { clipUrl, posterUrl, previewUrl, stillUrl, thumbUrl } from './collections.ts';

  let { collection, n, label, expanded = false }: {
    collection: string; n: number; label: string; expanded?: boolean;
  } = $props();
  const mobile = phone || import.meta.env.MODE === 'v1';
  let box = $state<HTMLDivElement>();
  // The gallery changes shape at its container breakpoint. Profile tiles
  // stay wide even on a phone, and narrow desktop windows can be square.
  let size = $state<DOMRectReadOnly>();
  const shape = $derived(size?.width && size.height ? (size.height > size.width * 0.9 ? 'square' : 'wide') : undefined);
  let visible = $state(false);
  let foreground = $state(false);
  let retry = $state(0);
  let timer: ReturnType<typeof setTimeout>;

  onMount(() => {
    if (expanded) {
      viewers++;
      return () => { viewers--; };
    }
    if (!box) return;
    const sync = () => { foreground = !document.hidden; };
    sync();
    document.addEventListener('visibilitychange', sync);
    // Skip tiles swept past in a swipe. Offscreen cards retain just the still.
    let settle: ReturnType<typeof setTimeout>;
    const observer = new IntersectionObserver(entries => {
      const last = entries[entries.length - 1]!;
      clearTimeout(settle);
      if (last.isIntersecting && last.intersectionRatio > 0) {
        settle = setTimeout(() => { visible = true; }, 100);
      } else {
        visible = false;
      }
    }, { threshold: 0.001 });
    observer.observe(box);
    return () => {
      observer.disconnect();
      clearTimeout(settle);
      document.removeEventListener('visibilitychange', sync);
    };
  });

  // Scrolling away, opening another viewer or leaving the page cancels
  // queued work. Read the piece and shape here so a resize cancels it too.
  let preview = $state<string>();
  $effect(() => {
    preview = undefined;
    if (expanded || !visible || !foreground || viewers || !shape) return;
    const url = previewUrl(collection, n, shape === 'square');
    return queuePreview(() => { preview = url; });
  });

  // A transient download failure leaves the poster in place. Retry once,
  // and give the card a fresh attempt when it returns to the viewport.
  $effect(() => {
    if (preview) retry = 0;
    return () => clearTimeout(timer);
  });
  function failed(event: Event) {
    (event.currentTarget as HTMLImageElement).hidden = true;
    if (!retry) timer = setTimeout(() => { retry = 1; }, 1500);
  }
</script>

{#if !expanded}
  <div class="clip" bind:this={box} bind:contentRect={size} role="img" aria-label={label}>
    {#if shape}
      <img src={posterUrl(collection, n, shape === 'square')} alt="" loading="lazy" decoding="async" draggable="false"
        onerror={e => {
          const fallback = stillUrl(collection, n);
          if (e.currentTarget.getAttribute("src") !== fallback) e.currentTarget.setAttribute("src", fallback);
        }}/>
    {/if}
    {#if preview}
      {#key preview + retry}
        <img class="loop" src={preview} alt="" decoding="async" draggable="false" onerror={failed}/>
      {/key}
    {/if}
  </div>
{:else if mobile}
  <PhoneClip {collection} {n} {label}/>
{:else}
  <Clip clip={thumbUrl(collection, n)} full={clipUrl(collection, n)} {label}/>
{/if}

<style>
  .clip { position: relative; width: 100%; aspect-ratio: 16 / 9; overflow: hidden; background: #0c0c0c; }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
</style>
