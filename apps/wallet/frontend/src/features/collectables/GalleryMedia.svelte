<script module lang="ts">
  // A profile and its viewer can live in different Svelte roots on the phone.
  let viewers = $state(0);

  // Desktop cards share a single preview. Hover the whole button (including
  // the caption), and don't start a download for a card passing the cursor.
  let stopDesktop: (() => void) | undefined;
  function watchCard(card: HTMLButtonElement, play: (value: boolean) => void, visibility: (value: boolean) => void) {
    let visible = false;
    let timer: ReturnType<typeof setTimeout>;
    const stop = () => {
      clearTimeout(timer);
      if (stopDesktop === stop) stopDesktop = undefined;
      play(false);
    };
    const start = () => {
      if (viewers) return;
      if (stopDesktop !== stop) stopDesktop?.();
      stopDesktop = stop;
      play(true);
    };
    const sync = () => {
      clearTimeout(timer);
      if (!visible) return stop();
      if (card.matches(':focus-visible')) return start();
      if (!card.matches(':hover')) return stop();
      if (stopDesktop !== stop) {
        timer = setTimeout(() => {
          if (card.matches(':hover')) start();
        }, 55);
      }
    };
    const enter = (event: PointerEvent) => {
      if (event.pointerType === 'touch') return;
      document.addEventListener('scroll', sync, true);
      sync();
    };
    const leave = () => {
      document.removeEventListener('scroll', sync, true);
      if (!card.matches(':focus-visible')) stop();
    };
    const observer = new IntersectionObserver(entries => {
      visible = entries[entries.length - 1]!.intersectionRatio > 0;
      visibility(visible);
      sync();
    }, { threshold: 0.001 });
    observer.observe(card);
    card.addEventListener('pointerenter', enter);
    card.addEventListener('pointerleave', leave);
    card.addEventListener('focus', sync);
    card.addEventListener('blur', sync);
    return () => {
      observer.disconnect();
      document.removeEventListener('scroll', sync, true);
      card.removeEventListener('pointerenter', enter);
      card.removeEventListener('pointerleave', leave);
      card.removeEventListener('focus', sync);
      card.removeEventListener('blur', sync);
      stop();
    };
  }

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
  import HoverClip from './HoverClip.svelte';
  import { hoverSources, warmHover } from './hover.ts';
  import Clip from './Clip.svelte';
  import DraftMedia from './DraftMedia.svelte';
  import PreviewLoop, { previouslyLoaded } from './PreviewLoop.svelte';
  import PhoneClip from './PhoneClip.svelte';
  import { clipUrl, posterUrl, previewUrl, stillUrl, thumbUrl, type Review } from './collections.ts';

  let { collection, draft, n, label, autoplay = false, lightweight = false, expanded = false }: {
    collection: string; draft?: Review; n: number; label: string; autoplay?: boolean; lightweight?: boolean; expanded?: boolean;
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
  let visible = $state(false);
  const hover = $derived(visible && foreground && !viewers ? hoverSources(collection, n, draft) : undefined);
  $effect(() => {
    if (hover && box?.closest('.cbx-grid')) return warmHover(hover);
  });

  onMount(() => {
    if (expanded) {
      // A viewer can cover a hovered button without a pointerleave in WebKit.
      stopDesktop?.();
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
    const sync = () => {
      foreground = !document.hidden;
      if (!foreground && retained.has(release)) release();
    };
    sync();
    document.addEventListener('visibilitychange', sync);

    // Featured pieces follow visibility. Ordinary desktop tiles require hover or focus.
    const card = mobile || autoplay ? null : box.closest('button');
    if (card) {
      const unwatch = watchCard(card, value => {
        if (value) poster = true;
        active = value;
      }, value => visible = value);
      return () => {
        unwatch();
        ahead?.disconnect();
        document.removeEventListener('visibilitychange', sync);
      };
    }

    // Retain a row for a quick reversal without starting any new
    // offscreen downloads. A large scroll releases it immediately.
    let nearby = false;
    const proximity = gallery && new IntersectionObserver(entries => {
      nearby = entries[entries.length - 1]!.isIntersecting;
      if (!nearby && retained.has(release)) release();
    }, { root: gallery, rootMargin: '180px 0px' });
    proximity?.observe(box);

    // Defer first visits during a swipe. Returning tiles can start right away.
    let settle: ReturnType<typeof setTimeout>;
    const observer = new IntersectionObserver(entries => {
      const last = entries[entries.length - 1]!;
      clearTimeout(settle);
      if (last.isIntersecting && last.intersectionRatio > 0) {
        retained.delete(release);
        poster = true;
        if (autoplay || active || (shape && previouslyLoaded(previewUrl(collection, n, shape === 'square')))) {
          active = true;
        } else {
          settle = setTimeout(() => { active = true; }, 100);
        }
      } else if (nearby && foreground && !viewers && preview && previouslyLoaded(preview)) {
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
  let preview = $state<string>();
  $effect(() => {
    preview = undefined;
    if (expanded || !active || !foreground || viewers || !shape) return;
    const full = previewUrl(collection, n, shape === 'square');
    // A resize must not fetch a different shape for a retained tile.
    if (retained.has(release)) {
      release();
      return;
    }
    if (!mobile && !autoplay) { preview = full; return; }
    return queuePreview(() => { preview = full; });
  });
</script>

{#if !expanded}
  <div class="clip" bind:this={box} bind:contentRect={size} role="img" aria-label={label}>
    {#if shape && poster && draft}
      <DraftMedia {draft} {n} file={shape + '.jpg'}/>
    {:else if shape && poster}
      <img src={posterUrl(collection, n, shape === 'square')} alt="" loading="eager" decoding="async" draggable="false"
        fetchpriority={active ? 'high' : 'auto'}
        onerror={e => {
          const fallback = stillUrl(collection, n);
          if (e.currentTarget.getAttribute("src") !== fallback) e.currentTarget.setAttribute("src", fallback);
        }}/>
    {/if}
    {#each preview ? [preview] : [] as full (full)}
      {#if hover}
        {#key hover}
          <HoverClip source={hover} fallback={draft ? undefined : full}/>
        {/key}
      {:else if draft}
        <DraftMedia {draft} {n} file={mobile ? shape + '.webp' : 'large.mp4'}/>
      {:else}
        <PreviewLoop {full} video={mobile || lightweight ? undefined : clipUrl(collection, n)}/>
      {/if}
    {/each}
  </div>
{:else if draft}
  <div class="clip" role="img" aria-label={label}>
    <DraftMedia {draft} {n} file="still.jpg"/>
    <DraftMedia {draft} {n} file="large.mp4" expanded/>
  </div>
{:else if mobile}
  <PhoneClip {collection} {n} {label}/>
{:else}
  <Clip still={stillUrl(collection, n)} clip={thumbUrl(collection, n)} full={clipUrl(collection, n)} {label}/>
{/if}

<style>
  .clip { position: relative; width: 100%; aspect-ratio: 16 / 9; overflow: hidden; overflow: clip; background: #0c0c0c; }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
</style>
