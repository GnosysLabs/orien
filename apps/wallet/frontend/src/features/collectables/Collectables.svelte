<script lang="ts">
  import { tick, untrack, type Snippet } from 'svelte';
  import Gem from '@lucide/svelte/icons/gem';
  import { display } from '../../preferences.svelte.ts';
  import Insights from './Insights.svelte';
  import GalleryMedia from './GalleryMedia.svelte';
  import Viewer from './Viewer.svelte';
  import type { CollectableRow, CommunityClient } from '../../services/community.ts';
  import type { Tip } from '../community/tips.ts';
  import type { Pay } from './pay.ts';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import { catalog, refreshCatalog, preparingBanners, reviewsFor } from './catalog.svelte.ts';
  import { itemsOf, numbered, pieceName, stillUrl, toOrn, type Collection, type Review } from './collections.ts';

  let { menu, banner, exit, client, viewer, tip, pay }: {
    menu: Snippet; banner?: Snippet<[boolean?, boolean?]>; exit: () => void;
    client?: CommunityClient; viewer?: number | null; tip?: Tip; pay?: Pay;
  } = $props();
  const { t, format } = display();
  const nativeBack = import.meta.env.MODE === 'v1';
  let chosen = $state<string>();
  let open = $state<number>();
  let scroll: HTMLDivElement;
  let listTop = 0;
  let rows = $state.raw<Record<number, CollectableRow>>({});
  let tab = $state<'Gallery' | 'Holders' | 'Activity'>('Gallery');
  let listingError = $state(false);
  let stamp = 0;
  let clock = $state(Date.now());
  const now = $derived(Math.floor((clock + catalog.offset) / 1000));
  const drafts = $derived(reviewsFor(client, viewer));
  const entries = $derived<(Collection | Review)[]>([
    ...drafts.filter(d => !catalog.entries.some(c => c.id === d.id)), ...catalog.entries,
  ]);
  const collection = $derived(entries.find(c => c.id === chosen && c.names.length));
  const draft = $derived(collection && 'ready' in collection ? collection : undefined);
  function refresh() {
    void refreshCatalog(client, viewer, true, true);
  }

  // Keep the selected piece as uploads fill in gaps. Leave private review
  // if that collection is published or access changes.
  let previous: Review[] = [];
  $effect.pre(() => {
    const current = drafts;
    untrack(() => {
      const active = previous.find(d => d.id === chosen);
      if (active) {
        const next = current.find(d => d.id === active.id);
        if (!next) {
          open = undefined;
          chosen = undefined;
        } else if (open !== undefined) {
          const piece = active.ready[open];
          const index = piece === undefined ? -1 : next.ready.indexOf(piece);
          open = index < 0 ? undefined : index;
        }
      }
      previous = current;
    });
  });
  const items = $derived(collection ? itemsOf(collection) : []);
  const playable = $derived(draft ? draft.ready : items);

  function countdown(seconds: number) {
    return [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60].map(numbered).join(':');
  }

  $effect(() => {
    viewer;
    chosen = undefined;
    open = undefined;
  });
  $effect(() => {
    client; viewer;
    const update = () => { if (!document.hidden) refresh(); };
    update();
    const timer = setInterval(update, 60_000);
    document.addEventListener('visibilitychange', update);
    return () => { clearInterval(timer); document.removeEventListener('visibilitychange', update); };
  });
  $effect(() => {
    clock = Date.now();
    const scheduled = catalog.entries.filter(c => !c.names.length);
    if (!scheduled.length) return;
    const timer = setInterval(() => {
      const before = now;
      clock = Date.now();
      if (scheduled.some(c => c.opensAt > before && c.opensAt <= Math.floor((clock + catalog.offset) / 1000))) {
        refresh();
      }
    }, 1000);
    return () => clearInterval(timer);
  });

  async function reload() {
    const request = ++stamp;
    const id = chosen;
    if (!client || !viewer || !id || draft) return;
    try {
      const answer = await client.request(viewer, { kind: 'collectables', collection: id });
      if (request === stamp && chosen === id) {
        rows = Object.fromEntries(answer.items.map(item => [item.n, item]));
        listingError = false;
      }
    } catch { if (request === stamp && chosen === id) listingError = true; }
  }
  $effect(() => { rows = {}; listingError = false; void reload(); });

  async function enter(id: string) {
    listTop = scroll.scrollTop;
    tab = 'Gallery';
    chosen = id;
    await tick();
    scroll?.scrollTo(0, 0);
    scroll?.querySelector<HTMLElement>('.cbx-return')?.focus({ preventScroll: true });
  }
  export function home() {
    const id = chosen;
    open = undefined;
    chosen = undefined;
    refresh();
    void tick().then(() => {
      scroll?.scrollTo(0, id ? listTop : 0);
      if (id) scroll?.querySelector<HTMLElement>(`[data-id="${id}"]`)?.focus({ preventScroll: true });
    });
  }
  /** Whether Back stays on this page: from a piece or a collection to the list. */
  export function inside() { return open !== undefined || !!chosen; }
  export function back() { if (open !== undefined) open = undefined; else if (chosen) home(); else exit(); }
</script>

<div class="cbx-page">
  <header data-tauri-drag-region>
    {@render menu()}
    <h1><Gem size={17}/>{nativeBack && collection ? collection.name : t('Collectables')}</h1>
    <span class="cbx-drag" data-tauri-drag-region></span>
    {@render banner?.(false, true)}
  </header>
  <div class="cbx-scroll" bind:this={scroll}>
    <div class="cbx-in">
      {#if !collection && preparingBanners(viewer)}
        <span class="cbx-loading" role="status">{t('Loading…')}</span>
      {:else if !collection}
        {#each entries as c (c.id)}
          {@const scheduled = !c.names.length}
          <button type="button" class="cbx-hero" data-id={c.id} disabled={scheduled} onclick={() => enter(c.id)}>
            <span class="cbx-backdrop" aria-hidden="true">
              {#each c.covers as n}
                <span class="cbx-tile">
                  {#if 'ready' in c}
                    {#if c.posters[n]}<img src={c.posters[n]} alt="" decoding="sync" draggable="false"/>{/if}
                  {:else}
                    <img src={stillUrl(c.id, n)} alt="" loading="lazy" decoding="async" draggable="false"/>
                  {/if}
                </span>
              {/each}
            </span>
            <span class="cbx-hero-in">
              <strong>{c.name}</strong>
              {#if c.about}<span class="cbx-about">{c.about}</span>{/if}
              <span class="cbx-stats">
                <span><b>{c.count}</b>{c.count === 1 ? t('piece') : t('pieces')}</span>
                {#if scheduled}
                  <span>{format('Opens in {0}', countdown(Math.max(0, c.opensAt - now)))}</span>
                {:else}
                  {#if c.forSale !== undefined}<span><b>{c.forSale}</b>{t('for sale')}</span>{/if}
                  {#if c.floor}<span>{t('from')}<b>{toOrn(c.floor)}</b>ORN</span>{/if}
                  {#if c.mine}<span>{format('{0} owned', String(c.mine))}</span>{/if}
                {/if}
              </span>
            </span>
            {#if !scheduled}
              <span class="cbx-arrow"><ChevronRight size={20}/></span>
              {#if 'ready' in c}<span class="cbx-new">{t('Draft')}</span>
              {:else if c.opensAt && now - c.opensAt < 604800}<span class="cbx-new">{t('New collection')}</span>{/if}
            {/if}
          </button>
        {/each}
      {:else}
        {#if !nativeBack}
        <div class="cbx-detail">
          <button class="cbx-return" onclick={home}><ChevronLeft size={16}/>{t('Collectables')}</button>
          <h2>{collection.name}</h2>
        </div>
        {/if}
        {#if !draft}
          {#key collection.id}
            <Insights {collection} {rows} {client} {viewer} {listingError} {reload} bind:tab
              open={n => { const i = playable.indexOf(n); if (i >= 0) open = i; }}/>
          {/key}
        {/if}
        {#if draft || tab === 'Gallery'}
          {#if draft}
            <p class="cbx-rules"><Gem size={15}/>{t('Draft')} · {t('Preview')} · {draft.ready.length}/{draft.count}</p>
          {:else}
            <p class="cbx-rules"><Gem size={15}/><span>{format('Each collectable is one of a kind and can be owned by only one person. Open one to see its owner and price. Buy it from them with ORN, with no fee, and sell it again whenever you like. You can hold up to {0} from this collection, and feature one on your profile.', String(collection.limit))}</span></p>
          {/if}

          <div class="cbx-grid">
            {#each items as n (n)}
              {@const row = rows[n]}
              {@const ready = !draft || draft.ready.includes(n)}
              <button class="cbx-card" disabled={!ready} aria-label={collection.name + ' · ' + pieceName(collection, n)} onclick={() => open = playable.indexOf(n)}>
                <span class="cbx-art">
                  {#if ready}
                    <GalleryMedia collection={collection.id} {draft} {n} label={collection.name + ' · ' + pieceName(collection, n)}/>
                  {:else}
                    <span class="cbx-pending">{t('Pending')}</span>
                  {/if}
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
        {/if}
      {/if}
    </div>
  </div>

  {#if collection}
    <Viewer {draft} list={playable.map(n => ({ collection: collection.id, n }))} bind:index={open} {client} {viewer} {tip} {pay} changed={reload}/>
  {/if}
</div>

<style>
  .cbx-page { display: flex; flex-direction: column; min-height: 0; height: 100%; position: relative; container: cbx / inline-size; }
  header, h1 { display: flex; align-items: center; gap: 8px; }
  header { flex: none; height: 50px; padding: 0 20px 0 var(--traffic, 26px); border-bottom: 1px solid var(--stroke); }
  h1 { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; font-size: 13px; font-weight: 540; margin: 0; }
  .cbx-drag { flex: 1; align-self: stretch; }
  .cbx-page { --cbx-pad: clamp(16px, 3cqi, 40px); }
  .cbx-scroll { flex: 1; min-height: 0; overflow-y: auto; margin: 0; padding: 0; }
  .cbx-in { grid-template-columns: minmax(0, 1fr); margin-left: var(--inset, 0px); padding: var(--cbx-pad) var(--cbx-pad) 44px; display: grid; gap: 18px; max-width: 1400px; }

  .cbx-detail { display: grid; justify-items: start; gap: 10px; }
  .cbx-return { display: inline-flex; align-items: center; gap: 4px; min-height: 32px; padding: 0; color: var(--dim); background: none; border: none; font-size: 14px; cursor: pointer; }
  .cbx-return:hover { color: var(--ink); }
  .cbx-detail h2, .cbx-hero strong { font-size: clamp(21px, 2.3cqi, 28px); font-weight: 650; line-height: 1.2; letter-spacing: -.025em; margin: 0; overflow-wrap: anywhere; }
  .cbx-loading { color: var(--dim); font-size: 14px; }
  .cbx-hero { width: 100%; padding: 0; text-align: start; cursor: pointer; font: inherit; }
  .cbx-hero:disabled { cursor: default; opacity: 1; }
  .cbx-hero:enabled:hover { border-color: rgba(255,255,255,.48); }
  .cbx-hero:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
  .cbx-arrow, .cbx-new { display: grid; place-items: center; position: absolute; top: 16px; background: rgba(8,8,10,.65); border: 1px solid #ffffff38; border-radius: 24px; }
  .cbx-arrow { inset-inline-end: 16px; width: 34px; height: 34px; }
  .cbx-new { inset-inline-start: 16px; padding: 6px 12px; font-size: 12px; font-weight: 600; }

  .cbx-hero { position: relative; min-height: clamp(240px, 26cqi, 340px); overflow: hidden; isolation: isolate; border-radius: 18px; border: 1px solid var(--stroke);
    background: #0b0b0d; color: #fff; display: flex; align-items: flex-end; }
  .cbx-backdrop { position: absolute; inset: 0; z-index: -1; display: grid; grid-template-columns: repeat(3, 1fr); gap: 2px; }
  .cbx-tile { position: relative; overflow: hidden; }
  .cbx-tile img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; display: block; }
  .cbx-hero::after { content: ""; position: absolute; inset: 0; z-index: -1;
    background: linear-gradient(180deg, rgba(8, 8, 10, .1) 0%, rgba(8, 8, 10, .5) 40%, rgba(8, 8, 10, .92) 100%); }
  .cbx-hero-in { padding: 62px 22px 20px; overflow-wrap: anywhere; display: grid; gap: 8px; max-width: 640px; }
  .cbx-about { margin: 0; color: rgba(255, 255, 255, .78); font-size: 14px; line-height: 1.45; }
  .cbx-stats { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 6px; }
  .cbx-stats > span { display: inline-flex; align-items: baseline; gap: 5px; padding: 6px 12px; border-radius: 999px; font-size: 12.5px;
    color: rgba(255, 255, 255, .8); background: rgba(20, 20, 22, .72); border: 1px solid rgba(255, 255, 255, .14);
    font-variant-numeric: tabular-nums; }
  .cbx-stats b { color: #fff; font-weight: 650; font-size: 13.5px; }

  .cbx-rules { margin: 0; display: flex; gap: 10px; align-items: flex-start; color: var(--dim); font-size: 13px; line-height: 1.5; padding: 0 2px; }
  .cbx-rules :global(svg) { flex: none; margin-top: 2px; color: #5ad1c9; }

  .cbx-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 18px 14px; }
  .cbx-card { display: grid; gap: 9px; padding: 0; min-width: 0; text-align: left; background: none; border: 0; color: var(--ink); cursor: pointer; }
  .cbx-art { position: relative; display: block; border-radius: 14px; overflow: hidden; overflow: clip; border: 1px solid var(--stroke);
    background: #0c0c0c; transition: border-color .15s ease, box-shadow .15s ease; }
  @media (hover: hover) {
    .cbx-card:hover .cbx-art { border-color: color-mix(in srgb, var(--ink) 35%, transparent); box-shadow: 0 10px 30px rgba(0, 0, 0, .35); }
  }
  .cbx-card:disabled { cursor: default; }
  .cbx-pending { display: grid; aspect-ratio: 16/9; place-items: center; font-size: 13px; color: #bbb; }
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
    .cbx-hero-in { padding: 64px 16px 16px; }
    .cbx-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px 10px; }
    .cbx-art { border-radius: 12px; }
    .cbx-pending, .cbx-art :global(.clip) { aspect-ratio: 1 / 1; }
    .cbx-meta { flex-direction: column; align-items: flex-start; gap: 1px; }
    .cbx-name { font-size: 13.5px; max-width: 100%; }
  }
</style>
