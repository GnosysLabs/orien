<script module lang="ts">
  // A profile and its viewer can live in different Svelte roots on the phone.
  let viewers = $state(0);

  // Only recently visible, loaded loops may stay mounted just outside
  // the grid. Evict the oldest first, even on very wide displays.
  const retained = new Set<() => void>();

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
  import PreviewLoop, { previouslyLoaded } from './PreviewLoop.svelte';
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
  let active = $state(false);
  function release() {
    retained.delete(release);
    active = false;
  }
  let foreground = $state(false);

  onMount(() => {
    if (expanded) {
      for (const drop of retained) drop();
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
    // Retain a row for a quick reversal without starting any new
    // offscreen downloads. A large scroll releases it immediately.
    let nearby = false;
    const proximity = gallery && new IntersectionObserver(entries => {
      nearby = entries[entries.length - 1]!.isIntersecting;
      if (!nearby && retained.has(release)) release();
    }, { root: gallery, rootMargin: '180px 0px' });
    proximity?.observe(box);

    const sync = () => {
      foreground = !document.hidden;
      if (!foreground && retained.has(release)) release();
    };
    sync();
    document.addEventListener('visibilitychange', sync);
    // Defer first visits during a swipe. Returning tiles can start right away.
    let settle: ReturnType<typeof setTimeout>;
    const observer = new IntersectionObserver(entries => {
      const last = entries[entries.length - 1]!;
      clearTimeout(settle);
      if (last.isIntersecting && last.intersectionRatio > 0) {
        retained.delete(release);
        poster = true;
        if (active || (shape && previouslyLoaded(previewUrl(collection, n, shape === 'square')))) {
          active = true;
        } else {
          settle = setTimeout(() => { active = true; }, 100);
        }
      } else if (nearby && foreground && !viewers && preview && previouslyLoaded(preview.full)) {
        retained.add(release);
        if (retained.size > (mobile ? 2 : 4)) retained.values().next().value!();
      } else {
        release();
      }
    }, { threshold: 0.001 });
    observer.observe(box);
    return () => {
      ahead?.disconnect();
      proximity?.disconnect();
      retained.delete(release);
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
    if (expanded || !active || !foreground || viewers || !shape) return;
    const full = previewUrl(collection, n, shape === 'square');
    // A resize must not fetch a different shape for a retained tile.
    if (retained.has(release)) {
      release();
      return;
    }
    const opening = previewUrl(collection, n, shape === 'square', true);
    return queuePreview(() => { preview = { full, opening }; });
  });
</script>

{#if !expanded}
  <div class="clip" bind:this={box} bind:contentRect={size} role="img" aria-label={label}>
    {#if shape && poster}
      <img src={posterUrl(collection, n, shape === 'square')} alt="" loading="eager" decoding="async" draggable="false"
        fetchpriority={active ? 'high' : 'auto'}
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
