<script lang="ts">
  import type { Snippet } from 'svelte';
  import Gem from '@lucide/svelte/icons/gem';
  import { display } from '../../preferences.svelte.ts';
  import GalleryMedia from './GalleryMedia.svelte';
  import Viewer from './Viewer.svelte';
  import type { CollectableRow, CommunityClient } from '../../services/community.ts';
  import type { Tip } from '../community/tips.ts';
  import type { Pay } from './pay.ts';
  import { collections, itemsOf, numbered, pieceName, stillUrl, toOrn } from './collections.ts';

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

  // What the collection is doing right now, from the owners and prices the Market sent.
  const forSale = $derived(items.filter(n => rows[n]?.price).length);
  const floor = $derived(items.reduce<number | undefined>((low, n) => {
    const price = rows[n]?.price;
    if (!price) return low;
    return low === undefined || price < low ? price : low;
  }, undefined));
  const known = $derived(Object.keys(rows).length > 0);

  export function home() { open = undefined; }
  export function back() { if (open !== undefined) open = undefined; else exit(); }

</script>

<div class="cbx-page">
  <header data-tauri-drag-region>
    {@render menu()}
    <h1><Gem size={17}/>{t('Collectables')}</h1>
    <span class="cbx-drag" data-tauri-drag-region></span>
    {@render banner?.(false, true)}
  </header>
  {#if collections.length > 1}
    <nav aria-label={t('Collectables')}>
      {#each collections as c}
        <button aria-pressed={chosen === c.id} onclick={() => { chosen = c.id; open = undefined; }}>{c.name}</button>
      {/each}
    </nav>
  {/if}
  <div class="cbx-scroll">
    <div class="cbx-in">
      <section class="cbx-hero">
        <div class="cbx-backdrop" aria-hidden="true">
          {#each [.3, .55, .8].map(f => items[Math.floor(f * items.length)] ?? 1) as n (collection.id + n)}<span class="cbx-tile"><img src={stillUrl(collection.id, n)} alt="" decoding="async" draggable="false"/></span>{/each}
        </div>
        <div class="cbx-hero-in">
          <h2>{collection.name}</h2>
          <p>{collection.about}</p>
          <div class="cbx-stats">
            <span><b>{collection.count}</b>{t('pieces')}</span>
            {#if known}
              <span><b>{forSale}</b>{t('for sale')}</span>
              {#if floor !== undefined}<span>{t('from')}<b>{toOrn(floor)}</b>ORN</span>{/if}
            {/if}
          </div>
        </div>
      </section>

      <p class="cbx-rules"><Gem size={15}/><span>{t('Each collectable is one of a kind and can be owned by only one person. Open one to see its owner and price. Buy it from them with ORN, with no fee, and sell it again whenever you like. You can hold up to 3 from each collection, and feature one on your profile.')}</span></p>

      <div class="cbx-grid">
        {#each items as n (n)}
          {@const row = rows[n]}
          <button class="cbx-card" aria-label={collection.name + ' · ' + pieceName(collection, n)} onclick={() => open = n - 1}>
            <span class="cbx-art">
              <GalleryMedia hold={open !== undefined} collection={collection.id} {n} label={collection.name + ' · ' + pieceName(collection, n)}/>
              <span class="cbx-no">#{numbered(n)}</span>
            </span>
            <span class="cbx-meta">
              <span class="cbx-name">{pieceName(collection, n)}</span>
              {#if row?.price}<span class="cbx-price"><b>{toOrn(row.price)}</b> ORN</span>
              {:else if row?.owner}<span class="cbx-price off">{t('Not for sale')}</span>{/if}
            </span>
          </button>
        {/each}
      </div>
    </div>
  </div>

  <Viewer list={items.map(n => ({ collection: collection.id, n }))} bind:index={open} {client} {viewer} {tip} {pay} changed={reload}/>
</div>

<style>
  .cbx-page { display: flex; flex-direction: column; min-height: 0; height: 100%; position: relative; container: cbx / inline-size; }
  header, h1, nav { display: flex; align-items: center; gap: 8px; }
  header { flex: none; height: 50px; padding: 0 20px 0 var(--traffic, 26px); border-bottom: 1px solid var(--stroke); }
  h1 { font-size: 13px; font-weight: 540; margin: 0; }
  .cbx-drag { flex: 1; align-self: stretch; }
  nav { flex: none; height: 52px; padding: 0 var(--cbx-pad); gap: 21px; border-bottom: 1px solid var(--stroke); }
  nav > button { height: 100%; font-size: 13px; font-weight: 520; padding: 2px 1px 0; color: var(--dim); border-bottom: 2px solid transparent; }
  nav > button[aria-pressed=true] { color: var(--ink); border-color: var(--accent); }
  .cbx-page { --cbx-pad: clamp(16px, 3cqi, 40px); }
  .cbx-scroll { flex: 1; min-height: 0; overflow-y: auto; margin: 0; padding: 0; }
  .cbx-in { margin-left: var(--inset, 0px); padding: var(--cbx-pad) var(--cbx-pad) 44px; display: grid; gap: 18px; max-width: 1400px; }

  /* The collection: its first piece, blurred and dark behind its name. */
  .cbx-hero { position: relative; min-height: clamp(240px, 26cqi, 340px); overflow: hidden; isolation: isolate; border-radius: 18px; border: 1px solid var(--stroke);
    background: #0b0b0d; color: #fff; display: flex; align-items: flex-end; }
  .cbx-backdrop { position: absolute; inset: 0; z-index: -1; display: grid; grid-template-columns: repeat(3, 1fr); gap: 2px; }
  .cbx-tile { position: relative; overflow: hidden; }
  .cbx-tile img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; display: block; }
  .cbx-hero::after { content: ""; position: absolute; inset: 0; z-index: -1;
    background: linear-gradient(180deg, rgba(8, 8, 10, .1) 0%, rgba(8, 8, 10, .5) 40%, rgba(8, 8, 10, .92) 100%); }
  .cbx-hero-in { padding: 22px 22px 20px; display: grid; gap: 8px; max-width: 640px; }
  .cbx-hero p { margin: 0; color: rgba(255, 255, 255, .78); font-size: 14px; line-height: 1.45; }
  .cbx-stats { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 6px; }
  .cbx-stats > span { display: inline-flex; align-items: baseline; gap: 5px; padding: 6px 12px; border-radius: 999px; font-size: 12.5px;
    color: rgba(255, 255, 255, .8); background: rgba(20, 20, 22, .72); border: 1px solid rgba(255, 255, 255, .14);
    font-variant-numeric: tabular-nums; }
  .cbx-stats b { color: #fff; font-weight: 650; font-size: 13.5px; }

  .cbx-rules { margin: 0; display: flex; gap: 10px; align-items: flex-start; color: var(--dim); font-size: 13px; line-height: 1.5; padding: 0 2px; }
  .cbx-rules :global(svg) { flex: none; margin-top: 2px; color: #5ad1c9; }

  .cbx-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 18px 14px; }
  .cbx-card { display: grid; gap: 9px; padding: 0; min-width: 0; text-align: left; background: none; border: 0; color: var(--ink); cursor: pointer; }
  .cbx-art { position: relative; display: block; border-radius: 14px; overflow: hidden; border: 1px solid var(--stroke);
    background: #0c0c0c; transition: border-color .15s ease, box-shadow .15s ease; }
  @media (hover: hover) {
    .cbx-card:hover .cbx-art { border-color: color-mix(in srgb, var(--ink) 35%, transparent); box-shadow: 0 10px 30px rgba(0, 0, 0, .35); }
  }
  .cbx-card:focus-visible .cbx-art { box-shadow: 0 0 0 2px var(--accent); }
  /* No backdrop blur here or on the hero's pills: a blur is redrawn from what is under it
     on every scroll frame, and dozens of them froze iPhones. Plain dark backgrounds instead. */
  .cbx-no { position: absolute; left: 8px; top: 8px; z-index: 3; font-size: 11px; font-weight: 650; color: #fff; padding: 2px 7px;
    border-radius: 99px; background: rgba(0, 0, 0, .62); font-variant-numeric: tabular-nums; }
  .cbx-meta { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; padding: 0 2px; min-width: 0; }
  .cbx-name { font-size: 14px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .cbx-price { flex: none; font-size: 12.5px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .cbx-price b { color: var(--ink); font-weight: 650; }
  .cbx-price.off { font-size: 12px; }

  /* Phones: two square tiles a row, name over price. */
  @container cbx (max-width: 600px) {
    .cbx-hero { min-height: 260px; border-radius: 16px; }
    .cbx-hero-in { padding: 18px 16px 16px; }
    .cbx-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px 10px; }
    .cbx-art { border-radius: 12px; }
    .cbx-art :global(.clip) { aspect-ratio: 1 / 1; }
    .cbx-meta { flex-direction: column; align-items: flex-start; gap: 1px; }
    .cbx-name { font-size: 13.5px; max-width: 100%; }
  }
</style>
