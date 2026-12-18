<script lang="ts">
  import Mark from '../../components/Mark.svelte';
  import Avatar from './Avatar.svelte';
  import type { Messenger, Person } from '../../services/messages.ts';
  import { envelopeLook, envelopeSkin, SPECKS } from '../looks/skins.ts';

  /**
   * The red side of the red envelope dialog: a full-bleed panel (a band on
   * phones) with an angular flap, the gold seal at its point and the amount.
   * `opened` folds the flap back; `fresh` plays that fold once, for the
   * envelope the person has just opened. `spent` mutes it. `skin` (an
   * envelope item id) repaints it; without one it is the plain red envelope.
   */
  let { amount, caption, from, picture, opened = false, fresh = false, spent = false, skin }: {
    amount?: string; caption?: string; from?: Person; picture?: Messenger['picture'];
    opened?: boolean; fresh?: boolean; spent?: boolean; skin?: string | null;
  } = $props();
  const uid = $props.id();
  const look = $derived(envelopeLook(skin));
  const fx = $derived(envelopeSkin(skin).fx);
</script>

<div class={['art', look.class, { opened, fresh, spent }]} style={look.style || undefined} aria-hidden="true">
  <svg class="floor" viewBox="0 0 200 100" preserveAspectRatio="none" fill="none">
    {#each Array(13) as _, i}
      <path d={`M100 0L${-140 + i * 40} 100`} vector-effect="non-scaling-stroke"/>
    {/each}
    {#each [0, 9, 21, 37, 58, 84] as y}
      <path d={`M0 ${y}H200`} vector-effect="non-scaling-stroke"/>
    {/each}
  </svg>
  <svg class="flap" viewBox="0 0 100 100" preserveAspectRatio="none">
    <defs>
      <linearGradient id={uid + '-flap'} x1="0" y1="0" x2="0" y2="1">
        <stop class="top" offset="0"/><stop class="bottom" offset="1"/>
      </linearGradient>
    </defs>
    <path class="shade" d="M0 0H100V10L50 100L0 10Z"/>
    <path fill={'url(#' + uid + '-flap)'} d="M0 0H100V8L50 96L0 8Z"/>
    <path class="edge" d="M0 8L50 96L100 8" fill="none" vector-effect="non-scaling-stroke"/>
  </svg>
  {#if fx}
    <span class={'fx fx-' + fx}>
      {#if fx === 'stars'}{#each SPECKS.slice(0, 14) as [x, y, size], i}
        <i style:left={50 + x / 2 + '%'} style:top={50 + y / 2 + '%'} style:--size={size * 1.7 + 'px'} style:animation-delay={-((i * 1.37) % 3.2) + 's'}></i>
      {/each}{/if}
    </span>
  {/if}
  <span class="seal"><Mark size={27}/></span>
  <div class="words">
    {#if amount}<strong class:long={amount.length > 9}>{amount}<span>ORN</span></strong>{/if}
    {#if from}
      <span class="from"><Avatar name={from.name} id={from.id} file={from.picture} look={from.look} load={picture} size={18}/>{caption}</span>
    {:else if caption}
      <span class="from">{caption}</span>
    {/if}
  </div>
</div>

<style>
  /* Everything hangs off --flap, the flap's depth as a share of the panel. */
  /* Every colour is a skin's (skins.ts, envelopeLook), falling back to the
     plain red envelope's own. */
  .art {
    --flap: 40%; --ease: cubic-bezier(.3, .7, .2, 1);
    position: relative; isolation: isolate; overflow: hidden; min-height: 100%; color: var(--env-ink, #fff1cf); text-align: center;
    background: radial-gradient(90% 50% at 50% 46%, var(--env-glow, #e3362e) 0%, transparent 72%),
      linear-gradient(168deg, var(--env-paper-1, #c3172a) 0%, var(--env-paper-2, #a10f20) 52%, var(--env-deep, #6c0816) 100%);
    box-shadow: inset -1px 0 var(--env-hairline, #ffc48a1f);
  }
  /* A skin's shades that the plain envelope sets by hand. */
  .art.env-skin {
    --env-deep: color-mix(in srgb, var(--env-paper-3) 74%, var(--env-shade));
    --env-hairline: color-mix(in srgb, var(--env-edge) 12%, transparent);
    --env-seal-hi: color-mix(in srgb, var(--env-seal-1) 55%, #fff);
    --env-seal-rim: color-mix(in srgb, var(--env-seal-4) 72%, #000);
    --env-seal-drop: color-mix(in srgb, var(--env-shade) 60%, transparent);
    --env-seal-line: color-mix(in srgb, var(--env-seal-4) 50%, transparent);
    --env-seal-glint: color-mix(in srgb, var(--env-seal-1) 70%, #fff);
    --env-ink-shade: color-mix(in srgb, var(--env-shade) 45%, transparent);
    --env-open: color-mix(in srgb, var(--env-flap-2) 70%, var(--env-shade));
    --env-open-ink: var(--env-edge);
    --env-open-drop: color-mix(in srgb, var(--env-shade) 55%, transparent);
    --env-open-ring: color-mix(in srgb, var(--env-open-ink) 25%, transparent);
    --env-warm: color-mix(in srgb, var(--env-glow) 26%, transparent);
  }
  /* Gold foil: dark words want a light edge, and its seal opens red. */
  .art.env-skin-gold { --env-ink-shade: #fff6d080; --env-open: var(--env-seal-2); --env-open-ink: var(--env-seal-ink); }
  .flap { position: absolute; inset: 0 0 auto; width: 100%; height: var(--flap); z-index: 1; transform-origin: top; overflow: visible; }
  .flap .top { stop-color: var(--env-flap-1, #e2402f); }
  .flap .bottom { stop-color: var(--env-flap-2, #c81d26); }
  .flap .shade { fill: var(--env-shade, #4d0511); opacity: .45; }
  .flap .edge { stroke: var(--env-edge, #ffd894); stroke-opacity: .7; stroke-width: 1; }
  .seal {
    position: absolute; z-index: 2; top: calc(var(--flap) - 31px); left: 50%; width: 60px; height: 60px; margin-left: -30px;
    display: grid; place-items: center; border-radius: 50%; overflow: hidden; color: var(--env-seal-ink, #8a3414);
    background: linear-gradient(135deg, var(--env-seal-1, #fff1bc), var(--env-seal-2, #e1a13b) 42%, var(--env-seal-3, #fff0aa) 74%, var(--env-seal-4, #c9731d));
    box-shadow: inset 0 1px 1px var(--env-seal-hi, #fffad9), 0 2px 0 var(--env-seal-rim, #a84d1b), 0 8px 18px var(--env-seal-drop, #4a000a99);
  }
  .seal::before { content: ''; position: absolute; inset: 4px; border-radius: 50%; border: 1px solid var(--env-seal-line, #b5672480);
    box-shadow: 0 1px var(--env-seal-glint, #fff7ca), inset 0 1px var(--env-seal-glint, #fff7ca); }
  .floor { position: absolute; inset: auto 0 0; width: 100%; height: 34%; z-index: -1;
    stroke: var(--env-line, #ffd38a); stroke-opacity: .17; stroke-width: 1;
    -webkit-mask: linear-gradient(transparent, #000 75%); mask: linear-gradient(transparent, #000 75%); }
  .words { position: absolute; z-index: 2; left: 20px; right: 20px; top: calc(var(--flap) + 50px); display: grid; justify-items: center; gap: 9px; min-width: 0; }
  strong { display: block; font-size: 40px; line-height: 1; font-weight: 640; letter-spacing: -.035em; color: var(--env-ink, #fff5da);
    font-variant-numeric: tabular-nums; text-shadow: 0 1px 2px var(--env-ink-shade, #5c000b66); overflow-wrap: anywhere; }
  strong.long { font-size: 28px; }
  strong span { margin-left: .22em; font-size: .46em; font-weight: 560; letter-spacing: .04em; color: var(--env-soft, #ffdca0); }
  .from { display: inline-flex; align-items: center; gap: 6px; min-width: 0; max-width: 100%; font-size: 12.5px; font-weight: 520; color: var(--env-soft, #ffdca0);
    overflow-wrap: anywhere; text-wrap: balance; }
  /* A skin's paper can be light: its small words keep a soft edge. */
  .art.env-skin .from { text-shadow: 0 1px 1px var(--env-ink-shade); }

  /* A skin's moving light, over the paper and the flap, under the seal and
     the words. Foil: a sheen that glides across and back. Aurora: soft bands
     of light that drift and return. Stars: specks that brighten and fade.
     Each runs forth and back (alternate), so it never jumps. */
  .fx { position: absolute; inset: 0; z-index: 1; overflow: hidden; pointer-events: none; }
  .fx-foil::before, .fx-aurora::before { content: ''; position: absolute; inset: -10% -100%; }
  .fx-foil::before { transform: translateX(-14%);
    background: linear-gradient(104deg, transparent 37%, #fff0 40%, #ffffff52 46.5%, #ffffff94 50%, #ffffff52 53.5%, #fff0 60%); }
  .fx-aurora::before { opacity: .4; mix-blend-mode: screen; filter: blur(10px);
    background: linear-gradient(118deg, transparent 28%, var(--env-glow) 36%, transparent 44%, transparent 50%, var(--env-line) 56%, transparent 63%); }
  .fx-stars i { position: absolute; width: var(--size); height: var(--size); margin: calc(var(--size) / -2); border-radius: 50%;
    background: #fff; box-shadow: 0 0 calc(var(--size) * 2) #ffffffa0; opacity: .55; }
  .spent .fx { opacity: .4; }
  @media (prefers-reduced-motion: no-preference) {
    .fx-foil::before { animation: foil 5.2s ease-in-out infinite alternate; }
    .fx-aurora::before { animation: aurora 11s ease-in-out infinite alternate; }
    .fx-stars i { animation: speck 3.2s ease-in-out infinite alternate; }
    .spent .fx :is(*, ::before) { animation-play-state: paused; }
  }
  @keyframes foil { 0%, 14% { transform: translateX(-30%); } 86%, 100% { transform: translateX(30%); } }
  @keyframes aurora { from { transform: translateX(-9%) skewX(-6deg); } to { transform: translateX(9%) skewX(6deg); } }
  @keyframes speck { from { opacity: .08; transform: scale(.6); } to { opacity: .95; transform: scale(1); } }

  /* Opened: the flap folds back to a lip, the seal turns red and gold, and
     the amount moves up into the middle with a warm glow behind it. */
  .opened .flap { transform: scaleY(.24); }
  .opened .seal { top: max(10px, calc(var(--flap) * .24 - 24px)); width: 48px; height: 48px; margin-left: -24px; color: var(--env-open-ink, #ffd98a); background: var(--env-open, #ae1620);
    border: 1.5px solid var(--env-open-ink, #ffd98a); box-shadow: 0 4px 12px var(--env-open-drop, #4a000a88); }
  .opened .seal::before { border-color: var(--env-open-ring, #ffd98a40); box-shadow: none; }
  .opened .words { top: calc(var(--flap) * .5 + 40px); }
  .opened .words::before { content: ''; position: absolute; inset: -34px -10px; z-index: -1; background: radial-gradient(closest-side, var(--env-warm, #ffcf7a3a), transparent); }
  .spent { filter: saturate(.4) brightness(.85); }

  @media (prefers-reduced-motion: no-preference) {
    .fresh .flap { animation: fold .55s var(--ease) both; }
    .fresh .seal { animation: lift .55s var(--ease) both; }
    .fresh .words { animation: rise .5s .15s var(--ease) both; }
  }
  @keyframes fold { from { transform: scaleY(1); } }
  @keyframes lift { from { top: calc(var(--flap) - 31px); width: 60px; height: 60px; margin-left: -30px; } }
  @keyframes rise { from { opacity: 0; transform: translateY(14px) scale(.94); } }

  @media (max-width: 640px) {
    .art { --flap: 34%; min-height: 0; height: 224px; box-shadow: inset 0 -1px var(--env-hairline, #ffc48a1f); }
    .words { top: calc(var(--flap) + 42px); }
    .opened .words { top: calc(var(--flap) * .5 + 40px); }
    .floor { height: 50%; }
    strong { font-size: 34px; }
  }
</style>
