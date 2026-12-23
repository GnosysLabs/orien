<script lang="ts">
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { CollectableRow } from '../../services/community.ts';
  import { catalog, refreshCatalog } from './catalog.svelte.ts';
  import { numbered, pieceName, toOrn } from './collections.ts';
  import { sharing, watchListings, type Piece } from './share.ts';
  import GalleryMedia from './GalleryMedia.svelte';

  let { piece }: { piece: Piece } = $props();
  const { t, format } = display();
  const scope = sharing();
  const collection = $derived(catalog.entries.find(c => c.id === piece.collection && pieceName(c, piece.n)));
  let active = $state(false);
  let row = $state.raw<CollectableRow>();
  function observe(node: HTMLElement) {
    let visible = false;
    const sync = () => active = visible && !document.hidden;
    const observer = new IntersectionObserver(entries => {
      visible = entries[entries.length - 1]!.isIntersecting;
      sync();
    }, { rootMargin: '200px' });
    observer.observe(node);
    document.addEventListener('visibilitychange', sync);
    return () => { document.removeEventListener('visibilitychange', sync); observer.disconnect(); };
  }
  $effect(() => {
    const client = scope?.client, viewer = scope?.viewer;
    const { collection: id, n } = piece;
    row = undefined;
    if (!active || !client) return;
    untrack(() => void refreshCatalog(client, viewer));
    if (viewer && collection) return watchListings(viewer, id, {
      client, update: items => row = items.find(item => item.n === n),
    });
  });
</script>

<div class="piece-card" {@attach observe}>
  {#if collection}
    {@const title = pieceName(collection, piece.n)}
    <button type="button" class="artwork" aria-label={title} onclick={() => scope?.open?.(piece)}>
      <GalleryMedia autoplay lightweight collection={piece.collection} n={piece.n} label={title}/>
    </button>
    <div class="info">
      <small>{collection.name} · #{numbered(piece.n)}</small>
      <div class="title">
        <strong>{title}</strong>
        {#if row?.price}<b>{toOrn(row.price)} ORN</b>{:else if row}<small>{t('Not for sale')}</small>{/if}
      </div>
      {#if row?.mine}<small>{t('You own this')}</small>{:else if row?.owner}<small>{format('Owned by {0}', row.owner)}</small>{/if}
      {#if row?.price && !row.mine && scope?.open}
        <button type="button" class="purchase" disabled={row.held} onclick={() => scope?.open?.(piece, row)}>
          {row.held ? t('Someone is buying this') : format('Buy for {0} ORN', toOrn(row.price))}
        </button>
      {/if}
    </div>
  {:else}
    <div class="info">{t('Not available')}</div>
  {/if}
</div>

<style>
  .piece-card { box-sizing: border-box; width: 100%; max-width: 420px; margin-top: 7px; border: 1px solid var(--stroke); border-radius: 15px; overflow: hidden; color: var(--ink); background: var(--surface); text-align: left; overflow-wrap: anywhere; }
  .artwork { display: block; width: 100%; padding: 0; border: 0; background: transparent; }
  .info { display: grid; gap: 4px; padding: 13px 15px 15px; }
  .title { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; font-size: calc(17px * var(--chat-text, 1)); line-height: 1.35; }
  .title b { font-size: calc(15px * var(--chat-text, 1)); white-space: nowrap; }
  small { color: var(--dim); font-size: calc(12.5px * var(--chat-text, 1)); line-height: 1.4; }
  .purchase { border: none; width: 100%; margin-top: 8px; padding: 10px; border-radius: 10px; font-size: calc(14px * var(--chat-text, 1)); font-weight: 600; color: var(--background); background: var(--ink); }
  .purchase:disabled { opacity: .75; -webkit-text-fill-color: currentColor; }
</style>
