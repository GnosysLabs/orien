<script lang="ts">
  import type { Snippet } from 'svelte';
  import Gem from '@lucide/svelte/icons/gem';
  import { display } from '../../preferences.svelte.ts';
  import Clip from './Clip.svelte';
  import Viewer from './Viewer.svelte';
  import type { CollectableRow, CommunityClient } from '../../services/community.ts';
  import type { Tip } from '../community/tips.ts';
  import type { Pay } from './pay.ts';
  import { collections, itemsOf, numbered, pieceName, thumbUrl, toOrn } from './collections.ts';

  let { menu, banner, exit, client, viewer, tip, pay }: {
    menu: Snippet; banner?: Snippet<[boolean?, boolean?]>; exit: () => void;
    client?: CommunityClient; viewer?: number | null; tip?: Tip; pay?: Pay;
  } = $props();
  const { t } = display();
  let chosen = $state(collections[0]!.id);
  // Which card is open large, as a place in the collection.
  let open = $state<number>();
  // Owners and prices, from the Market; the gallery works without them.
  let rows = $state<Record<number, CollectableRow>>({});
  async function reload() {
    if (!client || !viewer) { rows = {}; return; }
    try {
      const answer = await client.request(viewer, { kind: 'collectables', collection: chosen });
      rows = Object.fromEntries(answer.items.map(item => [item.n, item]));
    } catch { /* the gallery still shows; owners and prices come back on the next try */ }
  }
  $effect(() => { chosen; viewer; void reload(); });
  const collection = $derived(collections.find(c => c.id === chosen) ?? collections[0]!);
  const items = $derived(itemsOf(collection));

  export function home() { open = undefined; }
  export function back() { if (open !== undefined) open = undefined; else exit(); }

</script>

<div class="page">
  <header data-tauri-drag-region>
    {@render menu()}
    <h1><Gem size={17}/>{t('Collectables')}</h1>
    <span class="drag" data-tauri-drag-region></span>
    {@render banner?.(false, true)}
  </header>
  <div class="body">
    {#if collections.length > 1}
      <nav aria-label={t('Collectables')}>
        {#each collections as c}
          <button aria-pressed={chosen === c.id} onclick={() => { chosen = c.id; open = undefined; }}>{c.name}</button>
        {/each}
      </nav>
    {/if}
    <div class="scroll">
      <aside class="explain"><Gem size={18}/><p>{t('Each collectable is one of a kind and can be owned by only one person. Open one to see its owner and price. Buy it from them with ORN, with no fee, and sell it again whenever you like. You can hold up to 3 from each collection, and feature one on your profile.')}</p></aside>
      <div class="intro">
        <h2>{collection.name}</h2>
        <p>{collection.about}</p>
        <span class="count">{collection.count}</span>
      </div>
      <div class="grid">
        {#each items as n (n)}
          <button class="card" aria-label={collection.name + ' · ' + pieceName(collection, n)} onclick={() => open = n - 1}>
            <Clip hold={open !== undefined} clip={thumbUrl(collection.id, n)} label={collection.name + ' · ' + pieceName(collection, n)}/>
            <span class="no">#{numbered(n)} {pieceName(collection, n)}</span>
            {#if rows[n]?.price}<span class="cost">{toOrn(rows[n]!.price!)} ORN</span>{:else if rows[n]?.owner}<span class="cost off">{t('Not for sale')}</span>{/if}
          </button>
        {/each}
      </div>
    </div>
  </div>

  <Viewer list={items.map(n => ({ collection: collection.id, n }))} bind:index={open} {client} {viewer} {tip} {pay} changed={reload}/>
</div>

<style>
  .page, .body { display: flex; flex-direction: column; min-height: 0; height: 100%; position: relative; }
  header, h1, nav { display: flex; align-items: center; gap: 8px; }
  header { flex: none; height: 50px; padding: 0 20px 0 var(--traffic, 26px); border-bottom: 1px solid var(--stroke); }
  h1 { font-size: 13px; font-weight: 540; }
  .drag { flex: 1; align-self: stretch; }
  .body { margin-left: var(--inset, 0px); flex: 1; --pad: clamp(22px, 2.6vw, 40px); }
  nav { flex: none; height: 56px; padding: 0 var(--pad); gap: 21px; border-bottom: 1px solid var(--stroke); }
  nav > button { height: 100%; font-size: 13px; font-weight: 520; padding: 2px 1px 0; color: var(--dim); border-bottom: 2px solid transparent; }
  nav > button[aria-pressed=true] { color: var(--ink); border-color: var(--accent); }
  .scroll { flex: 1; min-height: 0; overflow: auto; padding: 0 var(--pad) 36px; }
  .explain { display: flex; gap: 14px; align-items: flex-start; margin-top: 22px; padding: 16px 18px; border-radius: 14px;
    border: 1px solid var(--stroke); background: var(--surface); color: var(--dim); line-height: 1.55; font-size: 13.5px; }
  .explain :global(svg) { flex: none; margin-top: 2px; color: var(--accent); }
  .explain p { margin: 0; }
  .intro { padding: 22px 0 16px; display: flex; align-items: baseline; gap: 12px; flex-wrap: wrap; }
  .intro h2 { font-size: 20px; font-weight: 600; }
  .intro p { color: var(--dim); font-size: 13px; flex: 1; min-width: 200px; }
  .count { color: var(--dim); font-size: 12.5px; font-variant-numeric: tabular-nums; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 250px), 1fr)); gap: 14px; }
  .card { position: relative; display: block; padding: 0; border-radius: 10px; overflow: hidden; text-align: left;
    border: 1px solid var(--stroke); background: var(--surface); transition: transform .15s ease, border-color .15s ease; }
  .card:hover { transform: translateY(-2px); border-color: var(--accent); }
  .card:focus-visible { box-shadow: 0 0 0 2px var(--accent); }
  .no { position: absolute; left: 8px; bottom: 7px; font-size: 11.5px; font-weight: 600; color: #fff; padding: 2px 7px;
    border-radius: 99px; background: rgba(0, 0, 0, .55); backdrop-filter: blur(6px); font-variant-numeric: tabular-nums; }
  .cost { position: absolute; right: 8px; bottom: 7px; font-size: 11.5px; font-weight: 600; color: #fff; padding: 2px 7px;
    border-radius: 99px; background: rgba(0, 0, 0, .55); backdrop-filter: blur(6px); font-variant-numeric: tabular-nums; }
  .cost.off { color: rgba(255, 255, 255, .72); }
  @media (max-width: 520px) {
    .grid { grid-template-columns: 1fr; }
  }
</style>
