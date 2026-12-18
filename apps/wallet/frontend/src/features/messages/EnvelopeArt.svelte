<script lang="ts">
  import Mark from '../../components/Mark.svelte';
  import Avatar from './Avatar.svelte';
  import type { Messenger, Person } from '../../services/messages.ts';

  /**
   * The red side of the red envelope dialog: a full-bleed panel (a band on
   * phones) with an angular flap, the gold seal at its point and the amount.
   * `opened` folds the flap back; `fresh` plays that fold once, for the
   * envelope the person has just opened. `spent` mutes it.
   */
  let { amount, caption, from, picture, opened = false, fresh = false, spent = false }: {
    amount?: string; caption?: string; from?: Person; picture?: Messenger['picture'];
    opened?: boolean; fresh?: boolean; spent?: boolean;
  } = $props();
</script>

<div class="art" class:opened class:fresh class:spent aria-hidden="true">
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
      <linearGradient id="envelope-flap" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#e2402f"/><stop offset="1" stop-color="#c81d26"/>
      </linearGradient>
    </defs>
    <path class="shade" d="M0 0H100V10L50 100L0 10Z"/>
    <path fill="url(#envelope-flap)" d="M0 0H100V8L50 96L0 8Z"/>
    <path class="edge" d="M0 8L50 96L100 8" fill="none" vector-effect="non-scaling-stroke"/>
  </svg>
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
  .art {
    --flap: 40%; --ease: cubic-bezier(.3, .7, .2, 1);
    position: relative; isolation: isolate; overflow: hidden; min-height: 100%; color: #fff1cf; text-align: center;
    background: radial-gradient(90% 50% at 50% 46%, #e3362e 0%, transparent 72%),
      linear-gradient(168deg, #c3172a 0%, #a10f20 52%, #6c0816 100%);
    box-shadow: inset -1px 0 #ffc48a1f;
  }
  .flap { position: absolute; inset: 0 0 auto; width: 100%; height: var(--flap); z-index: 1; transform-origin: top; overflow: visible; }
  .flap .shade { fill: #4d0511; opacity: .45; }
  .flap .edge { stroke: #ffd894; stroke-opacity: .7; stroke-width: 1; }
  .seal {
    position: absolute; z-index: 2; top: calc(var(--flap) - 31px); left: 50%; width: 60px; height: 60px; margin-left: -30px;
    display: grid; place-items: center; border-radius: 50%; overflow: hidden; color: #8a3414;
    background: linear-gradient(135deg, #fff1bc, #e1a13b 42%, #fff0aa 74%, #c9731d);
    box-shadow: inset 0 1px 1px #fffad9, 0 2px 0 #a84d1b, 0 8px 18px #4a000a99;
  }
  .seal::before { content: ''; position: absolute; inset: 4px; border-radius: 50%; border: 1px solid #b5672480; box-shadow: 0 1px #fff7ca, inset 0 1px #fff7ca; }
  .floor { position: absolute; inset: auto 0 0; width: 100%; height: 34%; z-index: -1;
    stroke: #ffd38a; stroke-opacity: .17; stroke-width: 1;
    -webkit-mask: linear-gradient(transparent, #000 75%); mask: linear-gradient(transparent, #000 75%); }
  .words { position: absolute; left: 20px; right: 20px; top: calc(var(--flap) + 50px); display: grid; justify-items: center; gap: 9px; min-width: 0; }
  strong { display: block; font-size: 40px; line-height: 1; font-weight: 640; letter-spacing: -.035em; color: #fff5da;
    font-variant-numeric: tabular-nums; text-shadow: 0 1px 2px #5c000b66; overflow-wrap: anywhere; }
  strong.long { font-size: 28px; }
  strong span { margin-left: .22em; font-size: .46em; font-weight: 560; letter-spacing: .04em; color: #ffdca0; }
  .from { display: inline-flex; align-items: center; gap: 6px; min-width: 0; max-width: 100%; font-size: 12.5px; font-weight: 520; color: #ffdca0;
    overflow-wrap: anywhere; text-wrap: balance; }

  /* Opened: the flap folds back to a lip, the seal turns red and gold, and
     the amount moves up into the middle with a warm glow behind it. */
  .opened .flap { transform: scaleY(.24); }
  .opened .seal { top: max(10px, calc(var(--flap) * .24 - 24px)); width: 48px; height: 48px; margin-left: -24px; color: #ffd98a; background: #ae1620;
    border: 1.5px solid #ffd98a; box-shadow: 0 4px 12px #4a000a88; }
  .opened .seal::before { border-color: #ffd98a40; box-shadow: none; }
  .opened .words { top: calc(var(--flap) * .5 + 40px); }
  .opened .words::before { content: ''; position: absolute; inset: -34px -10px; z-index: -1; background: radial-gradient(closest-side, #ffcf7a3a, transparent); }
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
    .art { --flap: 34%; min-height: 0; height: 224px; box-shadow: inset 0 -1px #ffc48a1f; }
    .words { top: calc(var(--flap) + 42px); }
    .opened .words { top: calc(var(--flap) * .5 + 40px); }
    .floor { height: 50%; }
    strong { font-size: 34px; }
  }
</style>
