<script lang="ts">
  // The sticker picker, from + in a chat: your own Orien in eight moods, in
  // what it wears now. A click sends one at once, as a reply when one is set.
  // The pack is a Rays shop item: until it's yours the stickers show greyed
  // with the way to the shop, and without an Orien, a sample one with how to
  // get your own. Whether the pack is yours comes from the shop (/me/shop)
  // through Community's client; without one, the Market decides on sending.
  import { onMount } from 'svelte';
  import Ray from '../../components/Ray.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { phone } from '../../platform.ts';
  import type { Label } from '../../labels.ts';
  import type { PetSummary } from '../../services/pets.ts';
  import { feed } from '../community/feed.svelte.ts';
  import Sticker from '../pets/Sticker.svelte';
  import { MOOD_NAME, MOODS, PACK, type StickerMood } from '../pets/stickers.ts';
  import { level, type Evo, type Stage } from '../pets/orien.ts';
  import { outfitOf, SAMPLE_ORIEN, type Outfit } from '../pets/outfits.ts';

  let { pet, pick, shop, adopt }: {
    /** Your Orien as the chats list knows it, until the shop says. */
    pet?: PetSummary | null;
    pick: (mood: StickerMood) => void;
    /** Opens the Rays shop on its Stickers tab. */
    shop?: () => void;
    /** Opens your Orien's chat, to adopt one. */
    adopt?: () => void;
  } = $props();
  const { t, format, settings } = display();
  const numbers = $derived(new Intl.NumberFormat(settings.language));
  const f = (() => { try { return feed(); } catch { return undefined; } })();
  onMount(() => { if (f) void f.loadShop(); });
  const sold = $derived(f?.shop?.items.find(item => item.id === PACK));
  /** Yours, not yet, or undefined while the shop loads. A shop that can't load leaves it to the Market. */
  const owned = $derived(!f || (!f.shop && !!f.shopIssue) ? true : f.shop ? f.shop.free || !!sold?.owned : undefined);
  const orien = $derived.by((): { seed: number; stage: Stage; evo?: Evo; outfit: Outfit | null } | null => {
    const known = f?.shop ? f.shop.orien : undefined;
    if (known) return { seed: Number(known.seed), stage: level(known.stage), evo: known.evo, outfit: outfitOf(f!.shop!.outfit) };
    if (known === null || !pet) return null;
    return { seed: Number(pet.seed), stage: level(pet.stage), evo: pet.evo, outfit: pet.outfit ?? null };
  });
  const face = $derived(orien ?? { seed: SAMPLE_ORIEN, stage: 'Regular' as Stage, evo: 0 as Evo, outfit: null });
  const usable = $derived(!!orien && owned === true);
  const name = (mood: StickerMood) => t(MOOD_NAME[mood] as Label);
</script>

<div class="grid" class:locked={owned === false || !orien} aria-busy={owned === undefined} role="group" aria-label={t('Stickers')}>
  {#each MOODS as mood (mood)}
    <button class="cell" disabled={!usable} title={name(mood)} onclick={() => pick(mood)}>
      <Sticker seed={face.seed} {mood} stage={face.stage} evo={face.evo} outfit={face.outfit} size={phone ? 66 : 76} label={name(mood)}/>
      <span>{name(mood)}</span>
    </button>
  {/each}
</div>
{#if !orien}
  <div class="get">
    <p>{t('Adopt an Orien to send stickers.')}</p>
    {#if adopt}<button class="action" onclick={adopt}>{t('Adopt an Orien')}</button>{/if}
  </div>
{:else if owned === false}
  <div class="get">
    <Ray size={22}/>
    <p>{t('Get the Orien sticker pack in the Rays shop.')}{#if sold}<small>{format('{0} Rays', numbers.format(Number(sold.price)))}</small>{/if}</p>
    {#if shop}<button class="action primary" onclick={shop}>{t('Open the Rays shop')}</button>{/if}
  </div>
{/if}

<style>
  /* Eight stickers, four by two, ruled like the shop's grid: hairlines between
     the cells and above and below them run edge to edge across the dialog. */
  .grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 1px; margin: 0 -26px;
    background: var(--divider); border-block: 1px solid var(--divider); }
  /* Nothing under it: the cells run down to the dialog's own edge, which closes it. */
  .grid:last-child { border-bottom: 0; margin-bottom: -26px; border-radius: 0 0 21px 21px; overflow: hidden; }
  .grid:last-child .cell { padding-bottom: 16px; }
  .cell { display: flex; flex-direction: column; align-items: center; gap: 2px; min-width: 0; padding: 12px 4px 10px; background: var(--panel); }
  .cell span { font-size: 11.5px; color: var(--dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%; }
  .cell:enabled:hover { background: color-mix(in oklab, var(--surface) 70%, var(--panel)); }
  .cell:enabled:hover span { color: var(--ink); }
  .cell:enabled:active { background: color-mix(in oklab, var(--accent) 10%, var(--panel)); }
  .cell :global(.sticker) { transition: transform .16s cubic-bezier(.2, .9, .3, 1.3); }
  .cell:enabled:hover :global(.sticker) { transform: scale(1.06) rotate(-3deg); }
  .cell:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  /* Until they're yours, or without an Orien: there to see, not to send. */
  .grid .cell:disabled { opacity: 1; cursor: default; }
  .locked .cell :global(.sticker) { opacity: .42; filter: grayscale(.7); }
  .grid[aria-busy=true] .cell { cursor: progress; }
  /* The way to get them, under the grid: what it takes, and the button. */
  .get { display: flex; align-items: center; gap: 12px; padding-top: 2px; }
  .get p { flex: 1; min-width: 0; margin: 0; font-size: 13px; line-height: 1.4; color: var(--ink); }
  .get small { display: block; margin-top: 2px; font-size: 12px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .get :global(svg) { flex: none; }
  .get .action { flex: none; }
  .get .primary { background: var(--ink); color: var(--background); border-color: transparent; }
  .get .primary:enabled:hover { background: var(--accent); color: var(--background); }
  @media (prefers-reduced-motion: reduce) { .cell :global(.sticker) { transition: none; } }
  @media (max-width: 560px) {
    /* The sheet is square at the bottom, over the iPhone's home bar. */
    .grid:last-child { border-radius: 0; }
    .grid:last-child .cell:nth-child(n + 5) { padding-bottom: calc(16px + env(safe-area-inset-bottom)); }
    .get { flex-wrap: wrap; }
    .get .action { flex: 1 1 100%; min-height: 44px; }
  }
</style>
