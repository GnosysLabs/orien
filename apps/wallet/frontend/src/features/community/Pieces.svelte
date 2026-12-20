<script lang="ts">
  import { catalog, refreshCatalog } from '../collectables/catalog.svelte.ts';
  import { pieceName } from '../collectables/collections.ts';
  import GalleryMedia from '../collectables/GalleryMedia.svelte';
  import Viewer from '../collectables/Viewer.svelte';
  import { feed } from './feed.svelte.ts';

  // Every collectable someone owns, moving, with its name.
  let { owned }: { owned: { collection: string; n: number }[] } = $props();
  const f = feed();
  $effect(() => { void refreshCatalog(f.client, f.you?.id); });
  let open = $state<number>();
  const shown = $derived(owned.flatMap(({ collection, n }) => {
    const found = catalog.entries.find(c => c.id === collection);
    return found ? [{ key: collection + '/' + n, collection, n, name: pieceName(found, n), of: found.name }] : [];
  }));
</script>

<div class="pieces">
  {#each shown as piece, i (piece.key)}
    <figure>
      <button class="open" aria-label={piece.of + ' · ' + piece.name} onclick={() => open = i}>
        <GalleryMedia collection={piece.collection} n={piece.n} label={piece.of + ' · ' + piece.name}/>
      </button>
      <figcaption><strong>{piece.name}</strong><small>{piece.of}</small></figcaption>
    </figure>
  {/each}
</div>
<Viewer list={shown} bind:index={open} client={f.client} viewer={f.you?.id} tip={f.actions.tip}/>

<style>
  .pieces { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 220px), 1fr)); gap: 14px; padding: 14px 0 28px; }
  /* The card clips its own video and never moves: a hover that shifted it left the playing
     video behind in the wrong place. */
  .open { position: relative; display: block; padding: 0; width: 100%; text-align: left; border-radius: 12px; overflow: hidden;
    border: 1px solid var(--stroke); transition: border-color .15s ease; }
  .open:hover { border-color: var(--accent); }
  figure { margin: 0; display: grid; gap: 8px; min-width: 0; }
  figcaption { display: grid; gap: 1px; padding-inline: 2px; }
  figcaption strong { font-size: 13.5px; font-weight: 600; }
  figcaption small { color: var(--dim); font-size: 12px; }
</style>
