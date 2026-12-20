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
  import PreviewLoop from './PreviewLoop.svelte';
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
  let poster = $state(false);
  let visible = $state(false);
  let foreground = $state(false);

  onMount(() => {
    if (expanded) {
      viewers++;
      return () => { viewers--; };
    }
    if (!box) return;
    // Measure against the gallery's own scroll area. A viewport margin
    // alone is clipped by that inner scroller. Keep each JPEG mounted
    // after it arrives so scrolling back reuses it and the HTTP cache.
    const gallery = box.closest('.cbx-scroll');
    let ahead: IntersectionObserver | undefined;
    if (gallery) {
      ahead = new IntersectionObserver(entries => {
        if (entries.some(entry => entry.isIntersecting)) {
          poster = true;
          ahead?.disconnect();
        }
      }, { root: gallery, rootMargin: '1100px 0px' });
      ahead.observe(box);
    } else {
      // Profiles, featured pieces and hover cards live outside the grid.
      poster = true;
    }
    const sync = () => { foreground = !document.hidden; };
    sync();
    document.addEventListener('visibilitychange', sync);
    // Skip tiles swept past in a swipe. Offscreen cards retain just the still.
    let settle: ReturnType<typeof setTimeout>;
    const observer = new IntersectionObserver(entries => {
      const last = entries[entries.length - 1]!;
      clearTimeout(settle);
      if (last.isIntersecting && last.intersectionRatio > 0) {
        poster = true;
        settle = setTimeout(() => { visible = true; }, 100);
      } else {
        visible = false;
      }
    }, { threshold: 0.001 });
    observer.observe(box);
    return () => {
      ahead?.disconnect();
      observer.disconnect();
      clearTimeout(settle);
      document.removeEventListener('visibilitychange', sync);
    };
  });

  // Scrolling away, opening another viewer or leaving the page cancels
  // queued work. Read the piece and shape here so a resize cancels it too.
  let preview = $state.raw<{ full: string; opening: string }>();
  $effect(() => {
    preview = undefined;
    if (expanded || !visible || !foreground || viewers || !shape) return;
    const full = previewUrl(collection, n, shape === 'square');
    const opening = previewUrl(collection, n, shape === 'square', true);
    return queuePreview(() => { preview = { full, opening }; });
  });
</script>

{#if !expanded}
  <div class="clip" bind:this={box} bind:contentRect={size} role="img" aria-label={label}>
    {#if shape && poster}
      <img src={posterUrl(collection, n, shape === 'square')} alt="" loading="eager" decoding="async" draggable="false"
        fetchpriority={visible ? 'high' : 'auto'}
        onerror={e => {
          const fallback = stillUrl(collection, n);
          if (e.currentTarget.getAttribute("src") !== fallback) e.currentTarget.setAttribute("src", fallback);
        }}/>
    {/if}
    {#each preview ? [preview] : [] as urls (urls.full)}
      <PreviewLoop full={urls.full} opening={urls.opening}/>
    {/each}
  </div>
{:else if mobile}
  <PhoneClip {collection} {n} {label}/>
{:else}
  <Clip clip={thumbUrl(collection, n)} full={clipUrl(collection, n)} {label}/>
{/if}

<style>
  .clip { position: relative; width: 100%; aspect-ratio: 16 / 9; overflow: hidden; overflow: clip; background: #0c0c0c; }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
</style>
