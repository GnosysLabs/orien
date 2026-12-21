<script lang="ts">
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import GalleryMedia from './GalleryMedia.svelte';
  import Share from './Share.svelte';
  import { sharing, updateListings, watchListings } from './share.ts';
  import Sales from './Sales.svelte';
  import Modal from '../../components/Modal.svelte';
  import Details from './Details.svelte';
  import type { CollectableRow, CommunityClient } from '../../services/community.ts';
  import type { Tip } from '../community/tips.ts';
  import type { Pay } from './pay.ts';
  import { catalog, refreshCatalog } from './catalog.svelte.ts';
  import { pieceName, type Review } from './collections.ts';

  // One collectable, large: the clip, who owns it and what it costs, with arrows through
  // the list it was opened from. Used on the Collectables page and on profiles.
  let { list, draft, buy, index = $bindable(), client, viewer, tip, pay, changed }: {
    draft?: Review; buy?: CollectableRow; list: { collection: string; n: number }[]; index: number | undefined;
    client?: CommunityClient; viewer?: number | null; tip?: Tip; pay?: Pay; changed?: () => void;
  } = $props();
  const { t } = display();
  const scope = sharing();
  let historyOpen = $state(false);
  let shareOpen = $state(false);
  $effect(() => { if (index !== undefined) void refreshCatalog(client, viewer); });
  $effect(() => { if (index === undefined) historyOpen = false; });
  const at = $derived(index === undefined ? undefined : list[index]);
  const collection = $derived(at && (draft ?? catalog.entries.find(c => c.id === at.collection)));
  let rows = $state<Record<string, CollectableRow>>({});

  async function reload() {
    const current = at;
    const account = viewer;
    if (draft || !current || !client || !viewer) return;
    try {
      const answer = await client.request(viewer, { kind: 'collectables', collection: current.collection });
      if (account !== viewer || current.collection !== at?.collection) return;
      updateListings(viewer, current.collection, answer.items);
      for (const item of answer.items) rows[current.collection + '/' + item.n] = item;
    } catch { /* owner and price come back on the next try */ }
    changed?.();
  }
  $effect(() => { viewer; rows = {}; });
  $effect(() => { at?.collection; viewer; void reload(); });

  // Keep the seller's controls in sync as a hold starts, expires or settles.
  // Reuse the collection poll already running for any visible shared cards.
  const row = $derived(at && rows[at.collection + '/' + at.n]);
  const selling = $derived(!!(row?.mine && row.price));
  $effect(() => {
    if (!selling || draft || !at || !client || !viewer) return;
    const { collection, n } = at;
    return watchListings(viewer, collection, { client, update(items) {
      const item = items.find(item => item.n === n);
      if (item) rows[collection + '/' + n] = item;
    } });
  });

  const close = () => { shareOpen = false; index = undefined; pull = 0; };
  // On a phone the sheet comes up from the bottom; pulling its handle down far enough closes it.
  let pull = $state(0);
  let from: number | undefined;
  function grab(event: PointerEvent) { from = event.clientY; (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId); }
  function drag(event: PointerEvent) { if (from !== undefined) pull = Math.max(0, event.clientY - from); }
  function drop() { if (from === undefined) return; from = undefined; if (pull > 90) close(); else pull = 0; }
  function step(by: number) {
    if (index === undefined || !list.length) return;
    index = (index + by + list.length) % list.length;
  }
  function keys(event: KeyboardEvent) {
    if (historyOpen || shareOpen || index === undefined || event.defaultPrevented) return;
    if (event.target instanceof Element && event.target.closest('.layer')) return;
    if (event.key === 'Escape') close();
    else if (event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement) return;
    else if (event.key === 'ArrowLeft') step(-1);
    else if (event.key === 'ArrowRight') step(1);
  }
</script>

<svelte:window onkeydown={keys}/>

{#if at && collection}
  {@const n = at.n}
  {@const label = collection.name + ' · ' + pieceName(collection, n)}
  <div class="view" role="dialog" aria-modal="true" aria-label={label}>
    <button class="shade" aria-label={t('Close')} onclick={close}></button>
    <div class="sheet" class:pulled={pull > 0} style:--pull="{pull}px">
      <div class="grab" aria-hidden="true" onpointerdown={grab} onpointermove={drag} onpointerup={drop} onpointercancel={drop}><i></i></div>
      <div class="stage">
        {#key at.collection + '/' + n}
          <GalleryMedia expanded {draft} collection={at.collection} {n} {label}/>
        {/key}
        <span class="of">{(index ?? 0) + 1} / {list.length}</span>
        {#if list.length > 1}
          <button class="glass side left" aria-label={t('Back')} onclick={() => step(-1)}><ChevronLeft size={20}/></button>
          <button class="glass side right" aria-label={t('Next')} onclick={() => step(1)}><ChevronRight size={20}/></button>
        {/if}
        <button class="glass top" aria-label={t('Close')} onclick={close}><X size={17}/></button>
      </div>
      {#if draft}
        <div class="draft-caption"><strong>{pieceName(draft, n)}</strong><span>{draft.name} · {t('Draft')}</span></div>
      {:else}
      {#key viewer + '/' + at.collection + '/' + n}
        <Details onhistory={() => historyOpen = true} onshare={scope?.send ? () => shareOpen = true : undefined} {buy} collection={at.collection} name={collection.name} title={pieceName(collection, n)} {n}
          {row} {client} {viewer} {tip} {pay} {reload}/>
      {/key}
      {/if}
    </div>
    <!-- Keep the full-size dialog outside the transformed, scrollable phone sheet. -->
    {#if !draft && historyOpen}
      <Modal z={42} title={pieceName(collection, n)} subtitle={t('Sale history')} close={() => historyOpen = false}>
        <Sales id={at.collection} piece={n}/>
      </Modal>
    {/if}
    {#if !draft && viewer && shareOpen}
      {#key viewer + '/' + at.collection + '/' + n}
        <Share {viewer} collection={at.collection} {n} name={collection.name} title={pieceName(collection, n)} close={() => shareOpen = false}/>
      {/key}
    {/if}
  </div>
{/if}

<style>
  .view { position: fixed; inset: 0; z-index: 30; display: grid; place-items: center; padding: 20px; }
  .shade { position: absolute; inset: 0; background: rgba(0, 0, 0, .72); cursor: default; }
  .sheet { position: relative; width: min(100%, 720px, max(320px, calc((100vh - 330px) * 16 / 9))); border-radius: 12px; overflow: hidden; background: var(--surface);
    border: 1px solid var(--stroke); box-shadow: 0 24px 80px rgba(0, 0, 0, .5); }
  .draft-caption { display: grid; gap: 5px; padding: 16px 20px; overflow-wrap: anywhere; }
  .draft-caption span { color: var(--dim); font-size: 13px; }
  .stage { position: relative; }
  .glass { position: absolute; display: grid; place-items: center; width: 38px; height: 38px; border-radius: 50%; color: #fff;
    background: rgba(0, 0, 0, .45); backdrop-filter: blur(10px); border: 1px solid rgba(255, 255, 255, .14);
    opacity: .85; transition: opacity .15s ease, background .15s ease, transform .15s ease; z-index: 3; }
  .glass:hover { opacity: 1; background: rgba(0, 0, 0, .65); }
  .glass.side { top: 50%; transform: translateY(-50%); }
  .glass.side:hover { transform: translateY(-50%) scale(1.06); }
  .glass.left { left: 12px; }
  .glass.right { right: 12px; }
  .glass.top { top: 12px; right: 12px; width: 34px; height: 34px; }
  .of { position: absolute; left: 12px; top: 12px; z-index: 3; font-size: 11.5px; font-weight: 600; color: #fff; padding: 4px 10px;
    border-radius: 99px; background: rgba(0, 0, 0, .45); backdrop-filter: blur(10px); font-variant-numeric: tabular-nums; }
  .grab { display: none; }
  /* Phones: a sheet that slides up from the bottom, the full width, with room for selling. */
  @media (max-width: 600px) {
    .view { place-items: end center; padding: 0; }
    .shade { animation: fade .22s ease both; }
    .sheet { width: 100%; max-height: calc(100% - var(--safe-top, env(safe-area-inset-top, 0px)) - 12px); overflow-y: auto;
      overscroll-behavior: contain; border-radius: 24px 24px 0 0; border-bottom: 0;
      padding-bottom: var(--safe-bottom, env(safe-area-inset-bottom, 0px));
      transform: translateY(var(--pull, 0px)); animation: rise .32s cubic-bezier(.2, .9, .25, 1) both; }
    .sheet:not(.pulled) { transition: transform .2s ease; }
    .grab { display: grid; place-items: center; height: 26px; touch-action: none; cursor: grab; }
    .grab i { width: 38px; height: 5px; border-radius: 99px; background: color-mix(in srgb, var(--ink) 28%, transparent); }
    .stage { margin: 0 12px; border-radius: 16px; overflow: hidden; }
    .glass.side { width: 34px; height: 34px; }
  }
  @keyframes rise { from { transform: translateY(100%); } }
  @keyframes fade { from { opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .sheet, .shade { animation: none; } }
</style>
