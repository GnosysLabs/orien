<script lang="ts">
  import { untrack } from 'svelte';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import GalleryMedia from '../features/collectables/GalleryMedia.svelte';
  import Featured from '../features/settings/Featured.svelte';
  import { catalog, refreshCatalog } from '../features/collectables/catalog.svelte.ts';
  import { pieceName } from '../features/collectables/collections.ts';
  import { collectablesClient } from './collectables-client.ts';
  import type { Invoke } from './crew-client.ts';

  import './phone-pieces.css';

  type Piece = { collection: string; n: number };
  // Collectables inside the 1.x phone screens. `featured`: the one clip someone shows on
  // their profile. `pieces`: everything they own, as the Collectables tab. `pick`: the
  // Featured collectable card of Edit Profile. Tapping a piece opens the large viewer.
  let { show, language, viewer, owned = [], featured = null, current, invoke, open }: {
    show: 'featured' | 'pieces' | 'pick'; language: string; viewer?: number | null;
    owned?: Piece[]; featured?: Piece | null; current: () => boolean; invoke: Invoke;
    open: (list: Piece[], index: number) => void;
  } = $props();
  setDisplay(new Display({ language: untrack(() => language) }));
  const client = collectablesClient({ invoke: (name, args) => invoke(name, args), viewer: untrack(() => viewer), current: () => current(), live: () => true });
  $effect(() => { void refreshCatalog(client, viewer); });
  const named = (p: Piece) => {
    const c = catalog.entries.find(c => c.id === p.collection);
    return c ? { ...p, name: pieceName(c, p.n), of: c.name } : undefined;
  };
  const shown = $derived(owned.flatMap(p => { const x = named(p); return x ? [x] : []; }));
  const top = $derived(featured ? named(featured) : undefined);
</script>

<div class="phone-pieces {show}">
  {#if show === 'featured' && top}
    <button class="open" aria-label={top.of + ' · ' + top.name} onclick={() => open([featured!], 0)}>
      <GalleryMedia collection={top.collection} n={top.n} label={top.of + ' · ' + top.name}/>
    </button>
    <small>{top.name} · {top.of}</small>
  {:else if show === 'pieces'}
    <div class="grid">
        {#each shown as piece, i (piece.collection + '/' + piece.n)}
          <figure>
            <button class="open" aria-label={piece.of + ' · ' + piece.name} onclick={() => open(shown, i)}>
              <GalleryMedia collection={piece.collection} n={piece.n} label={piece.of + ' · ' + piece.name}/>
            </button>
            <figcaption><strong>{piece.name}</strong><small>{piece.of}</small></figcaption>
          </figure>
        {/each}
    </div>
  {:else if show === 'pick' && viewer}
    <Featured {client} {viewer}/>
  {/if}
</div>

<style>
  .phone-pieces { display: grid; gap: 8px; text-align: left; }
  .open { position: relative; display: block; padding: 0; width: 100%; border-radius: 12px; overflow: hidden;
    border: 1px solid var(--line); background: #0c0c0c; }
  small { color: var(--dim); font-size: 12px; }
  .grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; padding: 4px 0 24px; }
  figure { margin: 0; display: grid; gap: 6px; min-width: 0; }
  figcaption { display: grid; gap: 1px; padding-inline: 2px; }
  figcaption strong { font-size: 13px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pick :global(h3) { margin: 0 0 4px; font-size: 15px; }
  .pick :global(.dim) { color: var(--dim); font-size: 13px; margin: 0 0 10px; }
</style>
