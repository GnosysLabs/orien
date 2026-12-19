<script lang="ts">
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import Sword from '@lucide/svelte/icons/sword';
  import Info from '@lucide/svelte/icons/info';
  import { display } from '../../preferences.svelte.ts';
  import { CLASS_COLOURS, CLASS_NAMES, type Card } from './battle.ts';
  import ClassTag from './ClassTag.svelte';

  // One of the four moves in the command panel: its name, class, uses left and, against this foe,
  // Strong or Weak. The little (i) says what it does, in the text box; the button itself only moves.
  let { card, uses, max, edge = 0, disabled = false, wide = false, onpick, ondescribe }: {
    card: Card; uses: number; max: number; edge?: -1 | 0 | 1; disabled?: boolean; wide?: boolean;
    onpick: () => void; ondescribe: (on: boolean) => void;
  } = $props();
  const { t, tr, format } = display();
  const hint = $derived(card.power > 0 ? edge : 0);
  const spent = $derived(uses <= 0 && !wide);
  const label = $derived([tr(card.name), t(CLASS_NAMES[card.class]), format('Uses left: {0} of {1}', uses, max),
    hint === 1 ? t('Strong hit') : hint === -1 ? t('Weak hit') : '', tr(card.effect)].filter(Boolean).join(' · '));
</script>

<div class="move" class:spent class:strong={hint === 1} class:weak={hint === -1} class:wide style:--c={CLASS_COLOURS[card.class]}
  onmouseenter={() => ondescribe(true)} onmouseleave={() => ondescribe(false)}>
  <button class="pick" {disabled} aria-label={label} onclick={onpick} onfocus={() => ondescribe(true)} onblur={() => ondescribe(false)}>
    <span class="name">{tr(card.name)}</span>
    <span class="meta">
      <ClassTag of={card.class} size={13}/>
      {#if card.power > 0}<span class="power" title={format('Power {0}', card.power)} aria-hidden="true"><Sword size={12} strokeWidth={2.4}/>{card.power}</span>{/if}
    </span>
    <span class="foot">
      {#if !wide}<span class="uses" aria-hidden="true"><b>{uses}</b>/{max}</span>{/if}
      {#if hint === 1}<span class="edge up"><ArrowUp size={12} strokeWidth={2.8}/>{t('Strong hit')}</span>
      {:else if hint === -1}<span class="edge down"><ArrowDown size={12} strokeWidth={2.8}/>{t('Weak hit')}</span>{/if}
    </span>
  </button>
  <button class="info" aria-label={format('What {0} does', tr(card.name))} onclick={() => ondescribe(true)}><Info size={14}/></button>
</div>

<style>
  .move { position: relative; min-width: 0; display: flex; --edge: transparent; }
  .pick { flex: 1; display: grid; grid-template-rows: auto auto 1fr; gap: 4px; min-height: 74px; padding: 8px 12px 8px 12px; text-align: start; min-width: 0;
    color: var(--ink); border-radius: 10px; border: 1px solid color-mix(in srgb, var(--c) 38%, var(--stroke));
    border-inline-start: 5px solid var(--c);
    background: linear-gradient(160deg, color-mix(in srgb, var(--c) 17%, var(--panel)), var(--panel) 70%);
    transition: transform .12s ease, box-shadow .12s ease, border-color .12s ease; }
  .pick:enabled:hover { transform: translateY(-2px); border-color: var(--c); box-shadow: 0 8px 20px color-mix(in srgb, var(--c) 22%, transparent); }
  .pick:enabled:active { transform: translateY(0) scale(.985); }
  .pick:focus-visible { outline: 2px solid var(--ink); outline-offset: 2px; }
  .pick:disabled { cursor: not-allowed; }
  .spent .pick:disabled { opacity: .4; filter: saturate(.3); }
  .strong .pick { border-color: #8fdc7a99; }
  .weak .pick { border-color: #ff8f8f66; }
  .name { padding-inline-end: 24px; font-size: 16px; font-weight: 700; letter-spacing: -.02em; line-height: 1.15; overflow-wrap: anywhere; }
  .meta { display: flex; align-items: center; gap: 10px; font-size: 12.5px; }
  .power { display: inline-flex; align-items: center; gap: 3px; font-size: 12px; font-weight: 650; color: var(--dim); font-variant-numeric: tabular-nums; }
  .foot { display: flex; align-items: flex-end; justify-content: space-between; gap: 4px; min-height: 18px; white-space: nowrap; }
  .uses { font-size: 13px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .uses b { color: var(--ink); font-size: 15px; font-weight: 720; }
  .spent .uses b { color: #ff8f8f; }
  .edge { display: inline-flex; align-items: center; gap: 2px; padding: 1px 6px 1px 3px; border-radius: 99px; font-size: 11px; font-weight: 700; white-space: nowrap; }
  .edge.up { background: #8fdc7a; color: #10220c; }
  .edge.down { background: #ff8f8f; color: #2a0d0d; }
  .info { position: absolute; top: 4px; inset-inline-end: 4px; width: 30px; height: 30px; display: grid; place-items: center; border-radius: 50%;
    color: var(--dim); }
  .info:hover { color: var(--ink); background: color-mix(in srgb, var(--ink) 10%, transparent); }
  .info:focus-visible { outline: 2px solid var(--ink); }
  .wide .pick { min-height: 64px; }
  @media (hover: none) { .pick:enabled:hover { transform: none; box-shadow: none; border-color: color-mix(in srgb, var(--c) 38%, var(--stroke)); } }
  @media (prefers-reduced-motion: reduce) { .pick { transition: none; } }
</style>
