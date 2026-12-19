<script lang="ts">
  // The sticker picker in a 1.x chat, from + beside the box: your own Orien in
  // eight moods, in what it wears now, as a sheet from the bottom. A tap sends
  // one at once (as a reply when one is set) and closes the sheet. Until the
  // pack is yours the stickers show greyed with the way to the Rays shop, and
  // without an Orien, a sample one with how to get your own. A shop that
  // can't be read leaves it to the Market, which says why when it won't send.
  import { onMount, untrack } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Ray from '../components/Ray.svelte';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import type { Label } from '../labels.ts';
  import Sticker from '../features/pets/Sticker.svelte';
  import { MOOD_NAME, MOODS, type StickerMood } from '../features/pets/stickers.ts';
  import { level, type Evo, type Stage } from '../features/pets/orien.ts';
  import { SAMPLE_ORIEN, type Outfit } from '../features/pets/outfits.ts';
  import type { PetSummary } from '../services/pets.ts';
  import { stickerShop, type Invoke, type StickerOrien, type StickerShop } from './stickers.ts';

  let { language, viewer, invoke, pet, reply, pick, shop, adopt, close }: {
    language: string; viewer: number | null; invoke: Invoke;
    /** Your Orien as Messages knows it (/pets/summary), until the shop says. */
    pet?: PetSummary | null;
    /** Whom the sticker answers, when a reply is set. */
    reply?: string;
    pick: (mood: StickerMood) => void;
    /** Opens the Rays shop on its Stickers tab. */
    shop?: () => void;
    /** Opens your Orien's chat, to adopt one. */
    adopt?: () => void;
    close: () => void;
  } = $props();
  const { t, format } = setDisplay(new Display({ language: untrack(() => language) }));
  const numbers = new Intl.NumberFormat(untrack(() => language));

  let known = $state<StickerShop>();
  onMount(() => {
    let live = true;
    void stickerShop(viewer, invoke).then(found => { if (live) known = found; });
    return () => { live = false; };
  });
  const loading = $derived(!known);
  const owned = $derived(known?.owned);
  const orien = $derived.by((): StickerOrien | null | undefined => {
    if (known?.orien !== undefined) return known.orien;
    if (pet) return { seed: Number(pet.seed), stage: level(pet.stage), evo: pet.evo, outfit: pet.outfit ?? null };
    return known ? null : undefined;
  });
  const face = $derived<{ seed: number; stage: Stage; evo?: Evo; outfit: Outfit | null }>(orien ?? { seed: SAMPLE_ORIEN, stage: 'Regular', evo: 0, outfit: null });
  const usable = $derived(!!orien && owned === true);
  const name = (mood: StickerMood) => t(MOOD_NAME[mood] as Label);

  // In from the bottom; out again before it goes.
  let shown = $state(false);
  onMount(() => { requestAnimationFrame(() => shown = true); });
  let leaving = false;
  function leave(then?: () => void) {
    if (leaving) return;
    leaving = true;
    shown = false;
    setTimeout(close, 200);
    then?.();
  }
  function send(mood: StickerMood) {
    if (!usable || leaving) return;
    pick(mood);
    leave();
  }
</script>

<svelte:window onkeydown={e => { if (e.key === 'Escape') leave(); }}/>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="veil" class:on={shown} onclick={e => { if (e.target === e.currentTarget) leave(); }}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label={t('Stickers')}>
    <span class="grab" aria-hidden="true"></span>
    <!-- Not a <header>: Wallet 1.x sizes every phone header for its screens. -->
    <div class="head">
      <div class="title">
        <b>{t('Stickers')}</b>
        {#if reply}<small>{t('Replying to')} <span>{reply}</span></small>{/if}
      </div>
      <button class="x" onclick={() => leave()} aria-label={t('Close')} title={t('Close')}><X size={14} strokeWidth={2.2}/></button>
    </div>
    <div class="grid" class:locked={!loading && !usable} aria-busy={loading} role="group" aria-label={t('Stickers')}>
      {#each MOODS as mood (mood)}
        <button class="cell" disabled={!usable} onclick={() => send(mood)}>
          <Sticker seed={face.seed} {mood} stage={face.stage} evo={face.evo} outfit={face.outfit} size={64} label={name(mood)}/>
          <span>{name(mood)}</span>
        </button>
      {/each}
    </div>
    {#if !loading && !orien}
      <div class="get">
        <p>{t('Adopt an Orien to send stickers.')}</p>
        {#if adopt}<button class="pill pearl" onclick={() => leave(adopt)}>{t('Adopt an Orien')}</button>{/if}
      </div>
    {:else if owned === false}
      <div class="get">
        <Ray size={22}/>
        <p>{t('Get the Orien sticker pack in the Rays shop.')}{#if known?.price}<small>{format('{0} Rays', numbers.format(known.price))}</small>{/if}</p>
        {#if shop}<button class="pill pearl" onclick={() => leave(shop)}>{t('Open the Rays shop')}</button>{/if}
      </div>
    {/if}
  </div>
</div>

<style>
  /* Wallet 1.x's own sheet over a chat: its veil, and on phones a sheet from
     the bottom with a grab bar (the people card's), elsewhere a card in the
     middle (the GIF picker's). Colours are the page's own. */
  .veil { position: fixed; inset: 0; z-index: 61; display: grid; place-items: center; padding: 24px;
    background: var(--veil); -webkit-backdrop-filter: blur(6px); backdrop-filter: blur(6px);
    opacity: 0; transition: opacity .2s ease; }
  .veil.on { opacity: 1; }
  .sheet { position: relative; width: min(400px, 100%); max-height: 100%; overflow-y: auto; padding: 18px 16px 16px;
    border: 1px solid var(--line); border-radius: 24px; background: var(--surface); color: var(--ink);
    box-shadow: 0 24px 60px rgba(0, 0, 0, .45); transform: scale(.96); transition: transform .2s ease;
    font: 14px/1.4 -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; -webkit-user-select: none; user-select: none; }
  .veil.on .sheet { transform: none; }
  .grab { display: none; }
  :global(body.phone) .veil { place-items: end center; padding: 0; }
  :global(body.phone) .sheet { width: 100%; max-height: 88vh; padding: 24px 12px calc(14px + var(--safe-bottom, env(safe-area-inset-bottom)));
    border-width: 1px 0 0; border-radius: 24px 24px 0 0; transform: translateY(100%); transition: transform .28s cubic-bezier(.2, .8, .2, 1); }
  :global(body.phone) .veil.on .sheet { transform: none; }
  :global(body.phone) .grab { display: block; position: absolute; top: 8px; left: 50%; width: 40px; height: 5px; margin-left: -20px;
    border-radius: 3px; background: rgba(var(--tint), .28); }

  .head { display: flex; align-items: center; gap: 10px; padding: 0 4px 0 6px; }
  .title { flex: 1; min-width: 0; display: grid; gap: 1px; }
  .title b { font: 600 19px/1.2 "Jost", sans-serif; letter-spacing: .01em; }
  .title small { font-size: 12.5px; color: var(--dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .title small span { color: var(--ink); font-weight: 600; }
  /* ✕ in the corner, as the GIF picker's. */
  .x { display: grid; place-items: center; flex: none; width: 36px; height: 36px; padding: 0; border: 0; border-radius: 50%;
    background: rgba(var(--tint), .06); color: var(--dim); cursor: pointer; }
  .x:active { background: rgba(var(--tint), .12); color: var(--ink); }

  /* Four by two: each sticker on a soft tile with its mood under it. */
  .grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 6px; margin-top: 12px; }
  .cell { display: flex; flex-direction: column; align-items: center; gap: 3px; min-width: 0; padding: 8px 2px 8px; border: 0; border-radius: 16px;
    background: none; color: var(--dim); font: inherit; cursor: pointer; -webkit-tap-highlight-color: transparent; }
  .cell span { max-width: 100%; font-size: 11.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .cell:enabled:active { background: rgba(var(--tint), .08); }
  .cell :global(.sticker) { transition: transform .16s cubic-bezier(.2, .9, .3, 1.3); }
  .cell:enabled:active :global(.sticker) { transform: scale(.92); }
  @media (hover: hover) {
    .cell:enabled:hover { background: rgba(var(--tint), .06); color: var(--ink); }
    .cell:enabled:hover :global(.sticker) { transform: scale(1.06) rotate(-3deg); }
  }
  .cell:focus-visible { outline: 2px solid var(--focus, var(--ink)); outline-offset: -2px; }
  /* Until they're yours, or without an Orien: there to see, not to send. */
  .cell:disabled { opacity: 1; cursor: default; }
  .locked .cell :global(.sticker) { opacity: .42; filter: grayscale(.7); }
  .grid[aria-busy=true] .cell :global(.sticker) { opacity: .6; }

  /* The way to get them, under the stickers: what it takes, and its button. */
  .get { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 12px; margin: 12px 4px 0; padding-top: 14px; border-top: 1px solid var(--line); }
  .get :global(svg) { flex: none; }
  .get p { flex: 1; min-width: 0; margin: 0; font-size: 13.5px; line-height: 1.4; color: var(--ink); }
  .get small { display: block; margin-top: 2px; font-size: 12px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .get .pill { flex: 1 1 100%; height: 44px; border-radius: 22px; font-size: 14px; }
  @media (prefers-reduced-motion: reduce) {
    .veil, .sheet, .cell :global(.sticker) { transition: none !important; }
  }
</style>
