<script lang="ts">
  // Someone's star sign, right after their name wherever it shows (chat
  // bylines, posts, chat headings). Draws nothing when they wear none and own no collectable.
  import type { Look } from '../../services/community.ts';
  import Gem from '@lucide/svelte/icons/gem';
  import Emblem from './Emblem.svelte';
  import GalleryMedia from '../collectables/GalleryMedia.svelte';
  import { catalog } from '../collectables/catalog.svelte.ts';
  import { pieceName } from '../collectables/collections.ts';
  import { display } from '../../preferences.svelte.ts';
  import { emblemOf } from './looks.ts';
  let { look, size = 15 }: { look?: Look | null; size?: number } = $props();
  const item = $derived(emblemOf(look));
  const { t } = display();
  // The gem names the collectable they feature ("collection/n"), or is "1" when they feature none.
  const piece = $derived.by(() => {
    const [id, n] = (look?.gem ?? '').split('/');
    const collection = catalog.entries.find(c => c.id === id);
    const number = Number(n);
    return collection && Number.isInteger(number) && number > 0 && number <= collection.names.length ? { collection, n: number } : undefined;
  });
  let at = $state<{ x: number; y: number; below: boolean }>();
  let gem = $state<HTMLElement>();
  function show() {
    if (!piece || !gem) return;
    const r = gem.getBoundingClientRect();
    const width = 240, x = Math.min(Math.max(8, r.left + r.width / 2 - width / 2), innerWidth - width - 8);
    const below = r.top < 190;
    at = { x, y: below ? r.bottom + 8 : r.top - 8, below };
  }
</script>

<!-- A collector's gem: they own one of the Collectables. Hovering it shows the one they feature. -->
{#if look?.gem}<span bind:this={gem} class="sign gem" title={piece ? undefined : t('Collector')} role="img"
  aria-label={piece ? t('Collector') + ' · ' + pieceName(piece.collection, piece.n) : t('Collector')}
  onmouseenter={show} onmouseleave={() => at = undefined}><Gem size={Math.round(size * .9)} strokeWidth={2.2}/></span>{/if}
{#if item}<span class="sign"><Emblem {item} {size}/></span>{/if}
{#if at && piece}
  <span class="peek" class:below={at.below} style:left="{at.x}px" style:top="{at.y}px" aria-hidden="true">
    <GalleryMedia collection={piece.collection.id} n={piece.n} label={pieceName(piece.collection, piece.n)}/>
    <span class="name"><b>{pieceName(piece.collection, piece.n)}</b><small>{piece.collection.name}</small></span>
  </span>
{/if}

<style>
  /* Its own small gap after the name, the same in running text and in rows. */
  .gem { color: #5ad1c9; }
  .sign { display: inline-flex; flex: none; vertical-align: middle; margin-inline-start: .3em; line-height: 0; }
  .peek { position: fixed; z-index: 60; width: 240px; display: grid; gap: 7px; padding: 6px 6px 9px; border-radius: 12px;
    background: var(--panel, #161616); border: 1px solid var(--stroke, #333); box-shadow: 0 14px 40px rgba(0, 0, 0, .45);
    transform: translateY(-100%); pointer-events: none; line-height: 1.3; text-align: left; font-weight: 400; }
  .peek.below { transform: none; }
  .peek :global(.clip) { border-radius: 8px; }
  .name { display: grid; gap: 1px; padding-inline: 4px; color: var(--ink, #fff); }
  .name b { font-size: 13px; font-weight: 600; }
  .name small { font-size: 11.5px; color: var(--dim, #999); }
</style>
