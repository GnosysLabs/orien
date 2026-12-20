<script lang="ts">
  import { collections, pieceName, thumbUrl } from '../collectables/collections.ts';
  import Clip from '../collectables/Clip.svelte';

  // Every collectable someone owns, moving, with its name.
  let { owned }: { owned: { collection: string; n: number }[] } = $props();
  const shown = $derived(owned.flatMap(({ collection, n }) => {
    const found = collections.find(c => c.id === collection);
    return found ? [{ key: collection + '/' + n, clip: thumbUrl(collection, n), name: pieceName(found, n), of: found.name }] : [];
  }));
</script>

<div class="pieces">
  {#each shown as piece (piece.key)}
    <figure>
      <Clip clip={piece.clip} label={piece.of + ' · ' + piece.name}/>
      <figcaption><strong>{piece.name}</strong><small>{piece.of}</small></figcaption>
    </figure>
  {/each}
</div>

<style>
  .pieces { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 220px), 1fr)); gap: 14px; padding: 14px 0 28px; }
  figure { margin: 0; display: grid; gap: 8px; }
  figure :global(.clip) { border-radius: 12px; border: 1px solid var(--stroke); }
  figcaption { display: grid; gap: 1px; padding-inline: 2px; }
  figcaption strong { font-size: 13.5px; font-weight: 600; }
  figcaption small { color: var(--dim); font-size: 12px; }
</style>
