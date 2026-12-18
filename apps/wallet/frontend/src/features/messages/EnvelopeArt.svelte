<script lang="ts">
  import Mark from '../../components/Mark.svelte';
  import Avatar from './Avatar.svelte';
  import type { Messenger, Person } from '../../services/messages.ts';

  /**
   * The red and gold top of the red envelope dialog: a shallow angular flap
   * with the gold seal at its point, who sent it, and the amount in gold.
   * `unit` sits small beside the amount; `label` is a line under it.
   * `fresh` celebrates an envelope the person has just opened: the seal
   * spins, gold bursts out of it and the amount counts up.
   */
  let { amount, unit = 'ORN', label, from, caption, picture, fresh = false }: {
    amount?: string; unit?: string; label?: string; from?: Person; caption?: string; picture?: Messenger['picture']; fresh?: boolean;
  } = $props();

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

<div class="hero" class:fresh aria-hidden="true">
  <svg class="lattice" width="100%" height="100%">
    <defs>
      <pattern id="envelope-lattice" width="28" height="28" patternUnits="userSpaceOnUse">
        <path d="M14 0L28 14L14 28L0 14Z M14 7L21 14L14 21L7 14Z" fill="none" stroke="#f6cf74" stroke-width=".7"/>
      </pattern>
    </defs>
    <rect width="100%" height="100%" fill="url(#envelope-lattice)"/>
  </svg>
  <svg class="flap" viewBox="0 0 100 46" preserveAspectRatio="none">
    <path class="shade" d="M0 0H100V3L50 48L0 3Z"/>
    <path class="fold" d="M0 0H100V1L50 45L0 1Z"/>
    <path class="edge" d="M0 1L50 45L100 1" vector-effect="non-scaling-stroke"/>
  </svg>
  {#each sparks as [x, y, delay]}
    <svg class="spark" style:left={x + '%'} style:top={y + '%'} style:animation-delay={delay + 's'} viewBox="-5 -5 10 10"><path d="M0-5Q.6-.6 5 0Q.6.6 0 5Q-.6.6-5 0Q-.6-.6 0-5Z"/></svg>
  {/each}
  <span class="seal"><Mark size={21}/></span>
  {#if fresh}
    <span class="burst">{#each bits as bit}<i style:--a={bit.a + 'deg'} style:--d={bit.d + 'px'} style:--s={bit.s + 'px'}></i>{/each}</span>
  {/if}
  <div class="words">
    {#if from}
      <span class="from"><Avatar name={from.name} id={from.id} file={from.picture} look={from.look} load={picture} size={20}/><span>{caption}</span></span>
    {:else if caption}
      <span class="from"><span>{caption}</span></span>
    {/if}
    {#if amount}
      <strong class:long={amount.length > 9}>{shown ?? amount}{#if unit}<small>{unit}</small>{/if}</strong>
    {/if}
    {#if label}<em>{label}</em>{/if}
  </div>
</div>

<style>
  .hero {
    --gold: linear-gradient(180deg, #fff6d2 0%, #ffd978 38%, #f0ac3a 72%, #ffe39a 100%);
    position: relative; isolation: isolate; overflow: hidden; flex: none; display: grid; justify-items: center;
    padding: 82px 24px 24px; color: #ffe3a6; text-align: center;
    background: radial-gradient(70% 90% at 50% 8%, #e42c33 0%, transparent 70%),
      linear-gradient(180deg, #c3132b 0%, #9b0c22 58%, #78071a 100%);
  }
  .hero::after { content: ''; position: absolute; inset: auto 0 0; height: 1px; background: linear-gradient(90deg, transparent, #f6cf74b0 20%, #fff0c0 50%, #f6cf74b0 80%, transparent); }
  .lattice { position: absolute; inset: 0; z-index: -1; opacity: .09; -webkit-mask: radial-gradient(90% 100% at 50% 100%, #000, transparent); mask: radial-gradient(90% 100% at 50% 100%, #000, transparent); }
  .flap { position: absolute; inset: 0 0 auto; width: 100%; height: 46px; overflow: visible; }
  .flap .shade { fill: #4d0511; opacity: .35; }
  .flap .fold { fill: #d42530; }
  .flap .edge { fill: none; stroke: #ffd894; stroke-opacity: .75; stroke-width: 1; }
  .seal {
    position: absolute; z-index: 2; top: 21px; left: 50%; width: 46px; height: 46px; margin-left: -23px;
    display: grid; place-items: center; border-radius: 50%; overflow: hidden; color: #8a3414;
    background: linear-gradient(135deg, #fff3c2, #e8a83d 42%, #fff0aa 72%, #cc7a1f);
    box-shadow: inset 0 1px 1px #fffbe0, 0 2px 0 #a84d1b, 0 6px 16px #4a000aaa;
  }
  .seal::before { content: ''; position: absolute; inset: 3px; border-radius: 50%; border: 1px solid #b5672470; }
  .seal::after { content: ''; position: absolute; inset: 0; background: linear-gradient(110deg, transparent 35%, #fffbe0cc 50%, transparent 65%); transform: translateX(-120%); }
  .words { position: relative; z-index: 1; display: grid; justify-items: center; gap: 6px; min-width: 0; max-width: 100%; }
  .from { display: inline-flex; align-items: center; gap: 7px; min-width: 0; max-width: 100%; font-size: 13px; font-weight: 540; color: #ffe3a6; }
  .from > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  strong {
    display: block; margin-top: 2px; font-size: 44px; line-height: 1.05; font-weight: 720; letter-spacing: -.035em; font-variant-numeric: tabular-nums;
    background: var(--gold); -webkit-background-clip: text; background-clip: text; color: transparent; overflow-wrap: anywhere;
    filter: drop-shadow(0 2px 3px #4a000a99);
  }
  strong.long { font-size: 32px; }
  strong small { margin-left: .2em; font-size: .4em; font-weight: 660; letter-spacing: .06em; color: #ffd98a; -webkit-text-fill-color: #ffd98a; }
  em { font-style: normal; font-size: 12px; font-weight: 600; letter-spacing: .1em; text-transform: uppercase; color: #ffd98a; }
  .spark { position: absolute; z-index: 0; width: 9px; height: 9px; fill: #ffe39a; opacity: .5; }
  .burst { position: absolute; z-index: 1; top: 44px; left: 50%; }
  .burst i { position: absolute; width: var(--s); height: var(--s); margin: calc(var(--s) / -2); border-radius: 1px; background: #ffd978; opacity: 0;
    transform: rotate(var(--a)) translateY(0); }
  .burst i:nth-child(3n) { background: #fff3c2; }
  .burst i:nth-child(4n) { background: #ff8a5c; }

  @media (prefers-reduced-motion: no-preference) {
    .spark { animation: twinkle 3.4s ease-in-out infinite; }
    .seal::after { animation: glint 4.5s 1s ease-in-out infinite; }
    .fresh .seal { animation: flip .7s cubic-bezier(.3, .7, .2, 1) both; }
    .fresh .burst i { animation: fly .95s .18s cubic-bezier(.15, .7, .3, 1) both; }
    .fresh strong { animation: pop .6s .1s cubic-bezier(.2, .9, .3, 1.3) both; }
  }
  @keyframes twinkle { 0%, 100% { opacity: .15; transform: scale(.6); } 50% { opacity: .85; transform: scale(1.1); } }
  @keyframes glint { 0%, 70% { transform: translateX(-120%); } 85%, 100% { transform: translateX(120%); } }
  @keyframes flip { from { transform: rotateY(0) scale(1.15); } to { transform: rotateY(720deg) scale(1); } }
  @keyframes fly { 0% { opacity: 1; transform: rotate(var(--a)) translateY(0); } 70% { opacity: 1; } 100% { opacity: 0; transform: rotate(var(--a)) translateY(calc(var(--d) * -1)) rotate(180deg); } }
  @keyframes pop { from { transform: scale(.6); opacity: 0; } }

  @media (max-width: 560px) {
    .hero { padding: 78px 20px 22px; }
    strong { font-size: 40px; }
  }
</style>
