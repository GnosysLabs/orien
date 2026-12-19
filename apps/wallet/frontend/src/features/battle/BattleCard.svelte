<script lang="ts">
  import Sword from '@lucide/svelte/icons/sword';
  import Shield from '@lucide/svelte/icons/shield';
  import { display } from '../../preferences.svelte.ts';
  import Orien from '../pets/Orien.svelte';
  import { PART_ART } from './art.ts';
  import { CLASS_COLOURS, CLASS_NAMES, type Card, type Fighter } from './battle.ts';
  import ClassTag from './ClassTag.svelte';
  import { tip } from './tip.ts';

  // A battle card as it sits in the hand: its energy cost, name, the part it
  // comes from, attack and shield, what else it does, and the face of the
  // Orien that plays it. Queued, it rises with its place in the order;
  // when it can't be played it greys out and says why. `compact` is the
  // phone's face: the same facts in rows, without the boxes, so the whole
  // effect fits a thumb-sized card.
  let { card, cost = card.energy, owner, order, muted = false, reason, flying = false, compact = false, onclick }: {
    card: Card; cost?: number; owner?: Fighter; order?: number; muted?: boolean; reason?: string; flying?: boolean;
    compact?: boolean; onclick?: () => void;
  } = $props();
  const { t, tr } = display();
  const look = $derived(owner?.look.kind === 'orien' ? owner.look : undefined);
  // A number keeps its unit on its line ("20 %" in German, say).
  const effect = $derived(tr(card.effect).replace(/(\d) (%)/g, '$1\u00a0$2'));
</script>

<button class="battle-card" class:queued={!!order} class:muted class:flying class:compact style:--c={CLASS_COLOURS[card.class]} {onclick}
  aria-pressed={!!order} aria-disabled={muted} aria-label={tr(card.name) + (compact && owner ? ' · ' + owner.name : '') + (reason ? ' · ' + reason : '')}
  use:tip={reason}>
  {#if compact}
    <span class="head">
      <span class="gem" class:cheaper={cost < card.energy} class:dearer={cost > card.energy} title={t('Energy')}>{cost}</span>
      <span class="stat" class:zero={!card.attack} title={t('Attack')}><Sword size={12} strokeWidth={2.3}/>{card.attack}</span>
      <span class="stat" class:zero={!card.shield} title={t('Shield')}><Shield size={12} strokeWidth={2.3}/>{card.shield}</span>
      {#if owner}
        <span class="owner" title={owner.name}>
          {#if look}<Orien seed={look.seed} stage={look.stage as never} outfit={look.outfit} size={22} close/>{:else}{owner.name}{/if}
        </span>
      {/if}
    </span>
    <span class="title">
      <span class="name">{tr(card.name)}</span>
      <span class="sign" title={t(CLASS_NAMES[card.class])}><ClassTag of={card.class} size={14} bare/></span>
    </span>
    <span class="effect">{effect}</span>
    {#if order}<span class="order">{order}</span>{/if}
  {:else}
    <span class="top">
      <span class="gem" class:cheaper={cost < card.energy} class:dearer={cost > card.energy} title={t('Energy')}>{cost}</span>
      <span class="name">{tr(card.name)}</span>
      {#if order}<span class="order">{order}</span>{/if}
    </span>
    <span class="art">
      <svg viewBox="0 0 60 40" aria-hidden="true">{@html PART_ART[card.part + '-' + card.variant] ?? ''}</svg>
      <ClassTag of={card.class} size={12}/>
    </span>
    <span class="nums">
      <span class:zero={!card.attack} title={t('Attack')}><Sword size={13} strokeWidth={2.2}/>{card.attack}</span>
      <span class:zero={!card.shield} title={t('Shield')}><Shield size={13} strokeWidth={2.2}/>{card.shield}</span>
    </span>
    <span class="effect">{effect}</span>
    {#if owner}
      <span class="who">
        {#if look}<Orien seed={look.seed} stage={look.stage as never} outfit={look.outfit} size={20} close/>{/if}
        <span>{owner.name}</span>
      </span>
    {/if}
  {/if}
</button>

<style>
  .battle-card {
    position: relative; display: flex; flex-direction: column; gap: 7px; width: 100%; height: 100%; padding: 9px 10px 10px;
    text-align: start; border-radius: 13px; color: var(--ink);
    border: 1.5px solid color-mix(in srgb, var(--c) 52%, transparent);
    background: linear-gradient(165deg, color-mix(in srgb, var(--c) 20%, var(--panel)) 0%, var(--panel) 58%);
    box-shadow: inset 0 0 0 3px var(--panel), inset 0 0 0 4px color-mix(in srgb, var(--c) 16%, transparent);
    transition: transform .16s ease, box-shadow .16s ease, opacity .16s ease;
  }
  .battle-card:enabled:hover:not(.muted) { transform: translateY(-3px); }
  .queued { transform: translateY(-8px); border-color: var(--c);
    box-shadow: inset 0 0 0 3px var(--panel), inset 0 0 0 4px color-mix(in srgb, var(--c) 30%, transparent), 0 10px 26px color-mix(in srgb, var(--c) 30%, transparent); }
  .battle-card.queued:enabled:hover { transform: translateY(-9px); }
  .muted { opacity: .42; filter: saturate(.4); cursor: not-allowed; }
  .flying { animation: fly .5s cubic-bezier(.3, .7, .3, 1) forwards; pointer-events: none; }
  @keyframes fly { to { transform: translateY(-60px) scale(.8); opacity: 0; } }
  .top { display: flex; align-items: center; gap: 8px; min-height: 28px; }
  .gem { flex: none; width: 26px; height: 28px; display: grid; place-items: center; font-weight: 750; font-size: 14px; color: #14100a;
    background: radial-gradient(circle at 35% 30%, #fff 0, var(--c) 58%, color-mix(in srgb, var(--c) 62%, #000) 100%);
    clip-path: polygon(50% 0, 100% 28%, 100% 72%, 50% 100%, 0 72%, 0 28%); font-variant-numeric: tabular-nums; }
  .gem.cheaper { background: radial-gradient(circle at 35% 30%, #fff 0, #8fdc7a 58%, #3f7a35 100%); }
  .gem.dearer { background: radial-gradient(circle at 35% 30%, #fff 0, #ff8f8f 58%, #8a3030 100%); }
  .name { flex: 1; min-width: 0; font-weight: 650; font-size: 14px; line-height: 1.15; letter-spacing: -.015em; overflow-wrap: break-word; word-break: normal; }
  .order { position: absolute; top: -10px; right: -8px; min-width: 24px; height: 24px; padding: 0 7px; border-radius: 99px; display: grid; place-items: center;
    font-size: 12.5px; font-weight: 750; background: var(--c); color: #14100a; font-variant-numeric: tabular-nums; box-shadow: 0 0 0 3px var(--panel); }
  .art { display: flex; align-items: center; justify-content: space-between; gap: 6px; height: 40px; padding: 0 8px 0 6px; border-radius: 9px;
    color: var(--c); font-size: 11.5px;
    background: radial-gradient(circle at 30% 60%, color-mix(in srgb, var(--c) 24%, transparent), transparent 72%), color-mix(in srgb, var(--background) 70%, transparent);
    border: 1px solid color-mix(in srgb, var(--c) 22%, transparent); }
  .art svg { width: 48px; height: 32px; flex: none; }
  .nums { display: flex; gap: 6px; }
  .nums > span { flex: 1; display: flex; align-items: center; gap: 5px; padding: 3px 7px; border-radius: 7px; font-size: 13.5px; font-weight: 680;
    background: color-mix(in srgb, var(--ink) 7%, transparent); font-variant-numeric: tabular-nums; }
  .nums > span.zero { color: var(--dim); font-weight: 500; }
  .effect { flex: 1; font-size: 12px; line-height: 1.38; color: color-mix(in srgb, var(--ink) 84%, var(--dim)); overflow-wrap: break-word; }
  .who { display: flex; align-items: center; gap: 6px; padding-top: 6px; border-top: 1px solid color-mix(in srgb, var(--c) 18%, var(--stroke));
    font-size: 11.5px; color: var(--dim); }
  .who > span { min-width: 0; overflow-wrap: anywhere; }

  /* ---- Compact (phones): the gem, attack and shield and whose card it is in one row, then the name with its class,
     then the whole effect. Nothing boxed inside the card. ---- */
  .compact { gap: 5px; padding: 9px 10px 11px; border-radius: 14px; }
  .compact .head { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 7px; min-height: 28px; }
  .compact .gem { width: 24px; height: 27px; }
  .compact .stat { display: inline-flex; align-items: center; gap: 2px; font-size: 14px; font-weight: 700; font-variant-numeric: tabular-nums; }
  .compact .stat :global(svg) { color: var(--dim); }
  .compact .stat.zero { color: var(--dim); font-weight: 500; }
  .compact .owner { margin-inline-start: auto; display: inline-grid; place-items: center; font-size: 12px; color: var(--dim); }
  .compact .title { display: flex; align-items: flex-start; gap: 6px; }
  .compact .name { flex: 1; min-width: 0; font-size: 14.5px; line-height: 1.2; overflow-wrap: break-word; }
  .compact .sign { flex: none; display: inline-grid; place-items: center; padding-top: 1px; }
  .compact .effect { font-size: 13px; line-height: 1.36; }
  /* Its place in the order sits on the corner, above the gem's row. */
  .compact .order { top: -11px; right: -7px; min-width: 26px; height: 26px; font-size: 13.5px; }
  .compact.queued { transform: translateY(-7px); }
  @media (prefers-reduced-motion: reduce) {
    .battle-card { transition: none; }
    .flying { animation: none; opacity: 0; }
  }
</style>
