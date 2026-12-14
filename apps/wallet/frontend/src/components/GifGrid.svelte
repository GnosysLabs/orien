<script lang="ts">
  import { onDestroy } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import { display } from '../preferences.svelte.ts';
  import type { GifCache } from '../services/gifs.ts';
  import type { Gif } from '../services/messages.ts';

  let { gifs, cache, client, pick, next, loadMore, square = false }: {
    gifs: Gif[]; cache: GifCache; client: { picture?(url: string): Promise<string> };
    next: number | null; loadMore: (page: number) => void;
    pick: (gif: Gif) => void; square?: boolean;
  } = $props();
  const { t } = display();

  // The marker sits inside the picker's scroll pane. Observe it once per
  // page so short results also fill the pane without a scroll event.
  function watchEnd(marker: HTMLElement, page: number) {
    const pages = new IntersectionObserver(([entry]) => {
      if (!entry?.isIntersecting || next !== page) return;
      pages.disconnect();
      loadMore(page);
    }, { root: marker.parentElement, rootMargin: '0px 0px 300px' });
    pages.observe(marker);
    return { destroy() { pages.disconnect(); pages.takeRecords(); } };
  }

  // The picker replaces this grid on a new query. Within a query pages
  // only append, so indices stay stable even when KLIPY repeats an item.
  const visible = new Set<number>();
  const pending = new Set<number>();
  const images = new SvelteMap<number, string>();
  const observer = new IntersectionObserver(entries => {
    for (const entry of entries) {
      const i = Number((entry.target as HTMLElement).dataset.index);
      if (entry.isIntersecting) visible.add(i);
      else {
        visible.delete(i);
        images.delete(i);
      }
    }
    fill();
  });
  function observe(node: HTMLButtonElement) {
    observer.observe(node);
    return { destroy: () => observer.unobserve(node) };
  }
  onDestroy(() => {
    visible.clear();
    observer.disconnect();
    observer.takeRecords();
  });

  // A fast scroll can pass many rows during one download. Recheck what's
  // visible each time a slot opens, instead of queuing every passing tile.
  function fill() {
    for (const i of visible) {
      if (pending.size >= 6) break;
      if (!pending.has(i) && !images.has(i)) void preview(i);
    }
  }
  async function preview(i: number) {
    pending.add(i);
    const url = gifs[i]!.preview;
    let src = '';
    try {
      src = await cache.image(url, async () => url.startsWith('data:') ? url : client.picture?.(url) ?? '');
    } catch { /* Retry if the tile comes back into view. */ }
    if (visible.has(i)) images.set(i, src);
    pending.delete(i);
    fill();
  }

  // Masonry: each GIF goes to the shortest column, so uneven heights leave no
  // holes. Placement of earlier items never changes when a page is appended,
  // so the indices the image loader tracks stay put.
  const COLUMNS = 3;
  const columns = $derived.by(() => {
    const placed: number[][] = Array.from({ length: COLUMNS }, () => []);
    const heights: number[] = Array(COLUMNS).fill(0);
    gifs.forEach((item, i) => {
      const ratio = square ? 1 : item.width && item.height ? item.height / item.width : 9 / 16;
      const shortest = heights.indexOf(Math.min(...heights));
      placed[shortest]!.push(i);
      heights[shortest]! += ratio;
    });
    return placed;
  });
</script>

<div class="grid" class:square>
  {#each columns as column}
    <div class="column">
      {#each column as i (i)}
        <button use:observe data-index={i} aria-label="GIF" onclick={() => pick(gifs[i]!)}
          style:aspect-ratio={square ? '1' : gifs[i]!.width && gifs[i]!.height ? gifs[i]!.width + '/' + gifs[i]!.height : '16/9'}>
          {#if images.get(i)}<img src={images.get(i)} alt=""/>
          {:else if images.has(i)}<small>{t('Not available')}</small>{/if}
        </button>
      {/each}
    </div>
  {/each}
</div>
{#key next}
  {#if next}<div class="end" aria-hidden="true" use:watchEnd={next}></div>{/if}
{/key}

<style>
  .end { height: 1px; margin-top: -1px; }
  .grid { display: flex; align-items: flex-start; gap: 5px; }
  .column { display: flex; flex: 1 1 0; min-width: 0; flex-direction: column; gap: 5px; }
  button { position: relative; width: 100%; overflow: hidden; border-radius: 5px; background: var(--surface); }
  .square button { border-radius: 7px; background: var(--selected); }
  img, small { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  small { display: grid; place-items: center; color: var(--dim); }
</style>
