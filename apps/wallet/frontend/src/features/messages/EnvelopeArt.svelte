<script lang="ts">
  import type { Snippet } from 'svelte';
  import Mark from '../../components/Mark.svelte';
  import Avatar from './Avatar.svelte';
  import type { Messenger, Person } from '../../services/messages.ts';
  import { envelopeLook, envelopeSkin, SPECKS } from '../looks/skins.ts';

  /**
   * The top of the red envelope dialog: a shallow angular flap with the seal
   * at its point, who sent it, and the amount. `unit` sits small beside the
   * amount; `label` is a line under it. `fresh` celebrates an envelope the
   * person has just opened: the seal spins, gold bursts out of it and the
   * amount counts up. `skin` (an envelope item id) repaints it; without one
   * it is the plain red and gold envelope.
   *
   * With `children` it is the whole dialog: in a wide window one landscape
   * 3:2 envelope, the same shape as the card in the chat, with the amount on
   * the left and the steps (`children`) on the right, in the envelope's own
   * colours; it keeps its size from closed to opened. In a narrow one (and
   * on phones, where the 1.x sheets mount it) it is the same 3:2 envelope
   * on top with the steps below. `aside` adds words under the amount
   * in the wide layout only.
   */
  let { amount, unit = 'ORN', label, from, caption, picture, fresh = false, skin, aside, children }: {
    amount?: string; unit?: string; label?: string; from?: Person; caption?: string; picture?: Messenger['picture']; fresh?: boolean;
    skin?: string | null; aside?: Snippet; children?: Snippet;
  } = $props();
  const uid = $props.id();
  const look = $derived(envelopeLook(skin));
  const fx = $derived(envelopeSkin(skin).fx);

  // Count the amount up from zero once, for an envelope just opened.
  let shown = $state<string>();
  $effect(() => {
    const target = amount;
    if (!fresh || !target || matchMedia('(prefers-reduced-motion: reduce)').matches) { shown = undefined; return; }
    const value = Number(target.replace(/,/g, ''));
    if (!Number.isFinite(value)) return;
    const places = target.split('.')[1]?.length ?? 0;
    const start = performance.now(), length = 800;
    let frame = 0;
    const step = (now: number) => {
      const p = Math.min(1, (now - start) / length);
      shown = p < 1 ? (value * (1 - (1 - p) ** 3)).toLocaleString('en-US', { minimumFractionDigits: places, maximumFractionDigits: places }) : undefined;
      if (p < 1) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  });

  const sparks = [[14, 30, 0], [86, 24, 1.1], [9, 72, 2.2], [91, 66, .6], [24, 52, 1.7], [77, 48, 2.8]] as const;
  const bits = Array.from({ length: 16 }, (_, i) => ({ a: i * 22.5 + (i % 2 ? 9 : -4), d: 70 + (i * 37) % 60, s: 3 + (i % 3) }));
</script>

<div class={['hero', look.class, { fresh, wide: !!children }]} style={look.style || undefined}>
  <div class="band">
    <div class="paper" aria-hidden="true">
      <svg class="lattice" width="100%" height="100%">
        <defs>
          <pattern id={uid + '-lattice'} width="28" height="28" patternUnits="userSpaceOnUse">
            <path d="M14 0L28 14L14 28L0 14Z M14 7L21 14L14 21L7 14Z" fill="none" stroke-width=".7"/>
          </pattern>
        </defs>
        <rect width="100%" height="100%" fill={'url(#' + uid + '-lattice)'}/>
      </svg>
      {#if fx}
        <span class={'fx fx-' + fx}>
          {#if fx === 'stars'}{#each SPECKS.slice(0, 14) as [x, y, size], i}
            <i style:left={50 + x / 2 + '%'} style:top={50 + y / 2 + '%'} style:--size={size * 1.5 + 'px'} style:animation-delay={-((i * 1.37) % 3.2) + 's'}></i>
          {/each}{/if}
        </span>
      {/if}
      <svg class="flap" viewBox="0 0 100 46" preserveAspectRatio="none">
        <defs>
          <linearGradient id={uid + '-flap'} x1="0" y1="0" x2="0" y2="1"><stop class="top" offset="0"/><stop class="bottom" offset="1"/></linearGradient>
        </defs>
        <path class="shade" d="M0 0H100V3L50 48L0 3Z"/>
        <path fill={'url(#' + uid + '-flap)'} d="M0 0H100V1L50 45L0 1Z"/>
        <path class="edge" d="M0 1L50 45L100 1" vector-effect="non-scaling-stroke"/>
      </svg>
      {#each sparks as [x, y, delay]}
        <svg class="spark" style:left={x + '%'} style:top={y + '%'} style:animation-delay={delay + 's'} viewBox="-5 -5 10 10"><path d="M0-5Q.6-.6 5 0Q.6.6 0 5Q-.6.6-5 0Q-.6-.6 0-5Z"/></svg>
      {/each}
    </div>
    <span class="seal" aria-hidden="true"><Mark size={21}/></span>
    {#if fresh}
      <span class="burst" aria-hidden="true">{#each bits as bit}<i style:--a={bit.a + 'deg'} style:--d={bit.d + 'px'} style:--s={bit.s + 'px'}></i>{/each}</span>
    {/if}
    <div class="legend">
      {#if from}
        <span class="from"><Avatar name={from.name} id={from.id} file={from.picture} look={from.look} load={picture} size={20}/><span>{caption}</span></span>
      {:else if caption}
        <span class="from"><span>{caption}</span></span>
      {/if}
      {#if amount}
        <strong class:long={amount.length > 9}>{shown ?? amount}{#if unit}<small>{unit}</small>{/if}</strong>
      {/if}
      {#if label}<em>{label}</em>{/if}
      {#if aside}<div class="aside">{@render aside()}</div>{/if}
    </div>
  </div>
  {#if children}<div class="steps">{@render children()}</div>{/if}
</div>

<style>
  /* Every colour is a skin's (skins.ts, envelopeLook), falling back to the
     plain envelope's own red and gold. */
  .hero {
    --gold: linear-gradient(180deg, #fff6d2 0%, #ffd978 38%, #f0ac3a 72%, #ffe39a 100%);
    --red: radial-gradient(70% 90% at 50% 8%, var(--env-glow, #e42c33) 0%, transparent 70%),
      linear-gradient(180deg, var(--env-paper-1, #c3132b) 0%, var(--env-paper-2, #9b0c22) 58%, var(--env-deep, #78071a) 100%);
    --flap: 46px; --seal: 46px;
    position: relative; isolation: isolate; display: flex; flex-direction: column; color: var(--env-soft, #ffe3a6);
  }
  /* The envelope itself: 3:2, the same shape as the card in the chat and the
     landscape dialog, on phones and in narrow windows too. */
  .band { position: relative; isolation: isolate; overflow: hidden; flex: none; display: grid; justify-items: center; align-content: center; aspect-ratio: 3 / 2;
    padding: 82px 24px 24px; text-align: center; }
  .paper { position: absolute; inset: 0; z-index: -1; overflow: hidden; background: var(--red); }
  .band::after { content: ''; position: absolute; inset: auto 0 0; height: 1px;
    background: linear-gradient(90deg, transparent, color-mix(in srgb, var(--env-edge, #f6cf74) 70%, transparent) 20%, var(--env-edge, #fff0c0) 50%, color-mix(in srgb, var(--env-edge, #f6cf74) 70%, transparent) 80%, transparent); }
  /* A skin's shades that the plain envelope sets by hand; its amount is its own ink. */
  .hero.env-skin {
    --env-deep: color-mix(in srgb, var(--env-paper-3) 74%, var(--env-shade));
    --gold: linear-gradient(180deg, var(--env-ink), color-mix(in srgb, var(--env-ink) 70%, var(--env-soft)));
    --env-drop: color-mix(in srgb, var(--env-shade) 60%, transparent);
    --env-seal-hi: color-mix(in srgb, var(--env-seal-1) 55%, #fff);
    --env-seal-rim: color-mix(in srgb, var(--env-seal-4) 72%, #000);
    --env-seal-line: color-mix(in srgb, var(--env-seal-4) 50%, transparent);
  }
  .hero.env-skin-gold { --env-drop: #fff6d070; }
  .lattice { position: absolute; inset: 0; z-index: -1; opacity: .09; stroke: var(--env-line, #f6cf74);
    -webkit-mask: radial-gradient(90% 100% at 50% 100%, #000, transparent); mask: radial-gradient(90% 100% at 50% 100%, #000, transparent); }
  .flap { position: absolute; z-index: 1; inset: 0 0 auto; width: 100%; height: var(--flap); overflow: visible; }
  .flap .top { stop-color: var(--env-flap-1, #dc2d33); }
  .flap .bottom { stop-color: var(--env-flap-2, #cc1f2b); }
  .flap .shade { fill: var(--env-shade, #4d0511); opacity: .35; }
  .flap .edge { fill: none; stroke: var(--env-edge, #ffd894); stroke-opacity: .75; stroke-width: 1; }
  .seal {
    position: absolute; z-index: 3; top: calc(var(--flap) - var(--seal) / 2); left: 50%; width: var(--seal); height: var(--seal); margin-left: calc(var(--seal) / -2);
    display: grid; place-items: center; border-radius: 50%; overflow: hidden; color: var(--env-seal-ink, #8a3414);
    background: linear-gradient(135deg, var(--env-seal-1, #fff3c2), var(--env-seal-2, #e8a83d) 42%, var(--env-seal-3, #fff0aa) 72%, var(--env-seal-4, #cc7a1f));
    box-shadow: inset 0 1px 1px var(--env-seal-hi, #fffbe0), 0 2px 0 var(--env-seal-rim, #a84d1b), 0 6px 16px var(--env-drop, #4a000aaa);
  }
  .seal::before { content: ''; position: absolute; inset: 3px; border-radius: 50%; border: 1px solid var(--env-seal-line, #b5672470); }
  .seal::after { content: ''; position: absolute; inset: 0; background: linear-gradient(110deg, transparent 35%, #fffbe0cc 50%, transparent 65%); transform: translateX(-120%); }
  .legend { position: relative; z-index: 2; display: grid; justify-items: center; gap: 6px; min-width: 0; max-width: 100%; }
  .from { display: inline-flex; align-items: center; gap: 7px; min-width: 0; max-width: 100%; font-size: 13px; font-weight: 540; }
  .from > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  strong {
    display: block; margin-top: 2px; font-size: 44px; line-height: 1.05; font-weight: 720; letter-spacing: -.035em; font-variant-numeric: tabular-nums;
    background: var(--gold); -webkit-background-clip: text; background-clip: text; color: transparent; overflow-wrap: anywhere;
    filter: drop-shadow(0 2px 3px var(--env-drop, #4a000a99));
  }
  strong.long { font-size: 32px; }
  strong small { margin-left: .2em; font-size: .4em; font-weight: 660; letter-spacing: .06em; color: var(--env-soft, #ffd98a); -webkit-text-fill-color: var(--env-soft, #ffd98a); }
  em { font-style: normal; font-size: 12px; font-weight: 600; letter-spacing: .1em; text-transform: uppercase; color: var(--env-soft, #ffd98a); }
  .spark { position: absolute; z-index: 0; width: 9px; height: 9px; fill: var(--env-edge, #ffe39a); opacity: .5; }
  .burst { position: absolute; z-index: 2; top: var(--flap); left: 50%; }
  .burst i { position: absolute; width: var(--s); height: var(--s); margin: calc(var(--s) / -2); border-radius: 1px; opacity: 0;
    background: var(--env-seal-2, #ffd978); transform: rotate(var(--a)) translateY(0); }
  .burst i:nth-child(3n) { background: var(--env-seal-1, #fff3c2); }
  .burst i:nth-child(4n) { background: var(--env-glow, #ff8a5c); }

  /* A skin's moving light, over the paper, under the flap, seal and legend.
     Foil: a sheen that glides across and back. Aurora: soft bands of light
     that drift and return. Stars: specks that brighten and fade. */
  .fx { position: absolute; inset: 0; z-index: 0; overflow: hidden; pointer-events: none; }
  .fx-foil::before, .fx-aurora::before { content: ''; position: absolute; inset: -10% -100%; }
  .fx-foil::before { transform: translateX(-14%);
    background: linear-gradient(104deg, transparent 37%, #fff0 40%, #ffffff52 46.5%, #ffffff94 50%, #ffffff52 53.5%, #fff0 60%); }
  .fx-aurora::before { opacity: .4; mix-blend-mode: screen; filter: blur(10px);
    background: linear-gradient(118deg, transparent 28%, var(--env-glow) 36%, transparent 44%, transparent 50%, var(--env-line) 56%, transparent 63%); }
  .fx-stars i { position: absolute; width: var(--size); height: var(--size); margin: calc(var(--size) / -2); border-radius: 50%;
    background: #fff; box-shadow: 0 0 calc(var(--size) * 2) #ffffffa0; opacity: .55; }

  @media (prefers-reduced-motion: no-preference) {
    .spark { animation: twinkle 3.4s ease-in-out infinite; }
    .seal::after { animation: glint 4.5s 1s ease-in-out infinite; }
    .fresh .seal { animation: flip .7s cubic-bezier(.3, .7, .2, 1) both; }
    .fresh .burst i { animation: fly .95s .18s cubic-bezier(.15, .7, .3, 1) both; }
    .fresh strong { animation: pop .6s .1s cubic-bezier(.2, .9, .3, 1.3) both; }
    .fx-foil::before { animation: foil 5.2s ease-in-out infinite alternate; }
    .fx-aurora::before { animation: aurora 11s ease-in-out infinite alternate; }
    .fx-stars i { animation: speck 3.2s ease-in-out infinite alternate; }
  }
  @keyframes twinkle { 0%, 100% { opacity: .15; transform: scale(.6); } 50% { opacity: .85; transform: scale(1.1); } }
  @keyframes glint { 0%, 70% { transform: translateX(-120%); } 85%, 100% { transform: translateX(120%); } }
  @keyframes flip { from { transform: rotateY(0) scale(1.15); } to { transform: rotateY(720deg) scale(1); } }
  @keyframes fly { 0% { opacity: 1; transform: rotate(var(--a)) translateY(0); } 70% { opacity: 1; } 100% { opacity: 0; transform: rotate(var(--a)) translateY(calc(var(--d) * -1)) rotate(180deg); } }
  @keyframes pop { from { transform: scale(.6); opacity: 0; } }
  @keyframes foil { 0%, 14% { transform: translateX(-30%); } 86%, 100% { transform: translateX(30%); } }
  @keyframes aurora { from { transform: translateX(-9%) skewX(-6deg); } to { transform: translateX(9%) skewX(6deg); } }
  @keyframes speck { from { opacity: .08; transform: scale(.6); } to { opacity: .95; transform: scale(1); } }

  .aside { display: none; }
  .hero.wide { width: min(440px, calc(100vw - 32px)); }

  /* The whole dialog, in a wide window: one landscape 3:2 envelope. The
     steps on the right take the envelope's colours: the dialog's own
     colour names (--ink, --stroke, ...) are set from the skin here. */
  @media (min-width: 700px) {
    .hero.wide {
      --flap: 66px; --seal: 56px;
      display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); width: min(750px, calc(100vw - 32px)); height: min(500px, calc(100dvh - 32px));
      overflow: hidden; background: var(--red);
    }
    .wide .band { position: static; overflow: visible; align-content: center; aspect-ratio: auto; padding: 96px 30px 40px; }
    .wide .band::after { content: none; }
    .wide .paper { background: none; }
    .wide .seal :global(span) { transform: scale(1.2); }
    .wide strong { font-size: 54px; }
    .wide strong.long { font-size: 36px; }
    .wide .aside { display: grid; gap: 8px; margin-top: 14px; max-width: 250px; font-size: 12px; line-height: 1.55; color: color-mix(in srgb, var(--env-soft, #ffe3a6) 82%, transparent); }
    .wide .steps {
      --ink: var(--env-ink, #fff3da); --dim: color-mix(in srgb, var(--env-soft, #ffdcae) 80%, transparent); --quiet: var(--env-soft, #ffe3b8);
      --stroke: color-mix(in srgb, var(--env-edge, #ffd68c) 26%, transparent); --surface: color-mix(in srgb, var(--env-shade, #3c000a) 32%, transparent);
      --selected: color-mix(in srgb, var(--env-edge, #ffd68c) 17%, transparent); --accent: var(--env-edge, #ffd894); --panel: transparent; --danger: #ffc9bd;
      position: relative; z-index: 2; display: flex; flex-direction: column; min-width: 0; min-height: 0; padding-top: 104px; color: var(--ink);
    }
    /* The fold between the two halves: a gold hairline under the seal. */
    .wide .steps::before { content: ''; position: absolute; left: 0; top: 106px; bottom: 30px; width: 1px;
      background: linear-gradient(transparent, color-mix(in srgb, var(--env-edge, #ffd68c) 45%, transparent) 18%, color-mix(in srgb, var(--env-edge, #ffd68c) 30%, transparent) 82%, transparent); }
    /* Its buttons are the seal's gold (a skin's seal colours), the rest outlined.
       .hero.wide ... .foot outranks the themes' .action.primary and Rewards' gold. */
    .hero.wide .steps :global(.foot .action.primary), .hero.wide .steps :global(.foot .action.gold) {
      border: 0; color: var(--env-seal-ink, #4a1606); font-weight: 680;
      background: linear-gradient(180deg, var(--env-seal-1, #ffe796), var(--env-seal-2, #f5bb45) 60%, var(--env-seal-4, #e29c2b));
      box-shadow: inset 0 1px color-mix(in srgb, var(--env-seal-1, #fff6cf) 80%, #fff), 0 6px 18px -8px var(--env-shade, #2a0006); }
    .hero.wide .steps :global(.foot .action.primary:enabled:hover), .hero.wide .steps :global(.foot .action.gold:enabled:hover) {
      color: var(--env-seal-ink, #4a1606); background: linear-gradient(180deg, var(--env-seal-1, #ffe796), var(--env-seal-2, #f5bb45) 60%, var(--env-seal-4, #e29c2b));
      filter: brightness(1.07) saturate(1.05); }
    .hero.wide .steps :global(.foot .action:not(.primary, .gold)) { border: 1px solid var(--stroke); color: var(--quiet); background: none; }
    .hero.wide .steps :global(.foot .action:not(.primary, .gold):enabled:hover) { color: var(--ink); background: var(--selected); }
  }

  @media (max-width: 560px) {
    .hero.wide { width: 100%; }
    .band { padding: 78px 20px 22px; }
    strong { font-size: 40px; }
  }
</style>
