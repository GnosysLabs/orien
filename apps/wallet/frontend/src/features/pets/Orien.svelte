<script lang="ts">
  import { onMount } from 'svelte';
  import { drawEgg, drawOrien, evoOf, type Evo, type Mood, type Stage } from './orien.ts';
  import { orbitFrames, type Outfit } from './outfits.ts';

  // An Orien drawn from its seed, alive: it bobs, blinks and breathes, in
  // whatever `outfit` it has on. Without a seed it's still an egg. `close`
  // is the small face for lists. `size` is the width; the box is as tall as
  // the drawing, so nothing it draws spills onto the text below it.
  let { seed, stage, evo = 0, mood, size = 120, close = false, portrait = false, eat = false, hop = false, egg = 'idle', label, outfit }: {
    seed?: number | null; stage?: Stage; evo?: Evo; mood?: Mood; size?: number; close?: boolean; portrait?: boolean; eat?: boolean; hop?: boolean;
    egg?: string; label?: string; outfit?: Outfit | null;
  } = $props();
  const still = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  // Polls replace the outfit object even when nothing has changed. Track
  // the slots individually so an identical response keeps the SVG alive.
  const hat = $derived(outfit?.hat), face = $derived(outfit?.face), neck = $derived(outfit?.neck);
  const back = $derived(outfit?.back), aura = $derived(outfit?.aura);
  const markup = $derived(seed == null ? drawEgg(egg) : drawOrien(seed, {
    stage, evo: evoOf(evo), mood, eat, close, portrait, still, outfit: { hat, face, neck, back, aura },
  }));
  let host: HTMLSpanElement;
  // Both halves of every orbit share the document timeline. Replacing a
  // row or opening a portrait can never restart it at the right edge.
  $effect(() => {
    if (!markup.includes('data-orbit')) return;
    const animations = Array.from(host.querySelectorAll<SVGGElement>('[data-orbit]'), node => {
      const [rx, ry, seconds, phase] = node.dataset.orbit!.split(' ').map(Number) as [number, number, number, number];
      const duration = seconds * 1000;
      const motion = node.animate(orbitFrames(rx, ry), { duration, iterations: Infinity });
      motion.startTime = -phase * duration;
      return motion;
    });
    return () => animations.forEach(motion => motion.cancel());
  });
  // The egg is drawn 120 × 150, the whole Orien 200 × 210 and both avatar views square.
  const tall = $derived(seed == null ? 150 / 120 : close || portrait ? 1 : 210 / 200);
  let blink = $state(false);
  onMount(() => {
    if (still || close) return;
    let timer: ReturnType<typeof setTimeout>;
    const next = () => {
      timer = setTimeout(() => { blink = true; timer = setTimeout(() => { blink = false; next(); }, 140); }, 2400 + Math.random() * 3200);
    };
    next();
    return () => clearTimeout(timer);
  });
</script>

<span bind:this={host} class="creature" class:blink class:hop class:close class:still role={label ? 'img' : undefined} aria-label={label}
  aria-hidden={label ? undefined : 'true'} style:width={size + 'px'} style:height={size * tall + 'px'}>{@html markup}</span>

<style>
  .creature { display: inline-grid; grid-template: 100% / 100%; flex: none; place-items: center; }
  .creature :global(svg) { display: block; width: 100%; height: 100%; overflow: visible; }
  .close :global(svg) { overflow: hidden; }
  .creature :global(.pet .bod) { transform-box: view-box; transform-origin: 100px 190px; animation: bob 2.6s ease-in-out infinite; }
  .creature :global(.pet.Visitor .bod) { animation-duration: 1.7s; }
  .creature :global(.pet.hungry .bod) { animation-duration: 3.8s; }
  .creature :global(.pet.asleep .bod) { animation: breathe 4.2s ease-in-out infinite; }
  .hop :global(.pet .bod) { animation: hop .7s cubic-bezier(.3, 1.6, .5, 1); }
  .close :global(.pet .bod) { animation: none; }
  .creature :global(.pet .eyes) { transform-box: fill-box; transform-origin: center; transition: transform .08s; }
  .blink :global(.pet .eyes) { transform: scaleY(.08); }
  .creature :global(.pet .mouth) { transform-box: fill-box; transform-origin: center; }
  .creature :global(.pet.eat .mouth) { animation: chomp .26s ease-in-out 8 alternate; }
  .creature :global(.pet .glow) { transform-box: fill-box; transform-origin: center; animation: glow 3s ease-in-out infinite; }
  .creature :global(.pet .zz) { animation: zz 2.4s linear infinite; opacity: 0; }
  .creature :global(.pet .zz:nth-of-type(2)) { animation-delay: .8s; }
  .creature :global(.pet .zz:nth-of-type(3)) { animation-delay: 1.6s; }
  .creature :global(.pet .tw) { transform-box: fill-box; transform-origin: center; animation: twinkle 1.8s ease-in-out infinite; }
  .creature :global(.pet .flick) { transform-box: fill-box; transform-origin: center bottom; animation: flick .5s ease-in-out infinite alternate; }
  /* What it wears moves with it: wings flap from the shoulder, a cape sways,
     a halo floats, notes drift up, a visor scans. */
  .creature :global(.pet .flap) { transform-box: fill-box; animation: flap 1.9s ease-in-out infinite; }
  .creature :global(.pet .flap.l) { transform-origin: 100% 70%; }
  .creature :global(.pet .flap.r) { transform-origin: 0% 70%; animation-name: flapr; }
  .creature :global(.pet .sway) { transform-box: fill-box; transform-origin: 50% 0; animation: sway 3.4s ease-in-out infinite; }
  .creature :global(.pet .float) { animation: float 2.6s ease-in-out infinite; }
  .creature :global(.pet .drift) { transform-box: fill-box; transform-origin: center; opacity: 0; animation: drift 4.4s ease-in-out infinite; }
  .creature :global(.pet .scan) { animation: scan 2.2s ease-in-out infinite; }
  @keyframes flap { 50% { transform: rotate(-9deg); } }
  @keyframes flapr { 50% { transform: rotate(9deg); } }
  @keyframes sway { 50% { transform: skewX(2.5deg) scaleY(1.02); } }
  @keyframes drift { 0% { opacity: 0; transform: translateY(8px); } 25%, 60% { opacity: .95; } 100% { opacity: 0; transform: translateY(-16px); } }
  @keyframes scan { 0%, 100% { transform: translateY(0); } 50% { transform: translateY(24px); } }
  /* The egg floats, nudges now and then and glows from inside; a band of
     colour sweeps its shell and light drifts up around it. */
  .creature :global(.egg .ef) { animation: float 4.8s ease-in-out infinite; }
  .creature :global(.egg .eshadow) { transform-box: fill-box; transform-origin: center; animation: eshadow 4.8s ease-in-out infinite; }
  .creature :global(.egg .eb) { transform-box: view-box; transform-origin: 60px 140px; }
  .creature :global(.egg.idle .eb) { animation: nudge 5.6s ease-in-out infinite; }
  .creature :global(.egg.w1 .eb) { animation: wobble .9s ease-in-out infinite; }
  .creature :global(.egg.w2 .eb) { animation: rock .45s ease-in-out infinite; }
  .creature :global(.egg.w3 .eb) { animation: shake .2s linear infinite; }
  .creature :global(.egg.pop .eb) { animation: pop .35s ease-in forwards; }
  .creature :global(.egg .core) { transform-box: fill-box; transform-origin: center; animation: beat 2.8s ease-in-out infinite; }
  .creature :global(.egg:is(.w1, .w2) .core) { animation-duration: 1.2s; }
  .creature :global(.egg:is(.w3, .pop) .core) { animation: surge .5s ease-in-out infinite; }
  .creature :global(.egg .heart) { transform-box: fill-box; transform-origin: center; animation: shine 6s ease-in-out infinite; }
  .creature :global(.egg .opal) { transform-box: view-box; transform-origin: 60px 78px; animation: spin 24s linear infinite; }
  .creature :global(.egg .sheen) { animation: sheen 7.5s cubic-bezier(.45, 0, .3, 1) infinite; }
  .creature :global(.egg .glint) { transform-box: fill-box; transform-origin: center; animation: glint 4s ease-in-out infinite; }
  .creature :global(.egg .mote) { transform-box: fill-box; transform-origin: center; opacity: 0; animation: rise 5.2s ease-in-out infinite; }
  .creature :global(.egg .rays) { transform-box: view-box; transform-origin: 60px 82px; animation: spin 60s linear infinite; }
  .creature :global(.egg .eglow) { transform-box: fill-box; transform-origin: center; animation: glow 4.2s ease-in-out infinite; }
  .creature :global(.egg.w3 .eglow) { animation-duration: .6s; }
  .creature :global(.egg.pop .eglow) { animation: flare .34s ease-out forwards; }
  .creature :global(.egg.pop :is(.rays, .motes)) { opacity: 0; transition: opacity .2s; }
  .creature :global(.egg.pop .eflash) { animation: eflash .34s ease-out forwards; }
  .creature :global(.egg .burst) { opacity: 0; transform-box: view-box; transform-origin: 60px 82px; }
  .creature :global(.egg.pop .burst) { animation: burst .34s ease-out forwards; }
  .creature :global(.egg .ck) { stroke-dasharray: 160; stroke-dashoffset: 160; transition: stroke-dashoffset .5s; }
  .creature :global(.egg:is(.w2, .w3, .pop) .ck1), .creature :global(.egg:is(.w3, .pop) .ck2) { stroke-dashoffset: 0; }
  /* In lists it stays put: only its light moves. */
  .creature :global(.egg.still .ef) { animation: none; }
  .still :global(*) { animation: none !important; transition: none !important; }
  @keyframes bob { 0%, 100% { transform: translateY(0) scale(1, 1); } 50% { transform: translateY(-6px) scale(.985, 1.02); } }
  @keyframes breathe { 50% { transform: scale(1.025, .975); } }
  @keyframes hop { 30% { transform: translateY(-26px) scale(.95, 1.06); } 60% { transform: translateY(0) scale(1.06, .94); } }
  @keyframes chomp { to { transform: scaleY(.25); } }
  @keyframes glow { 50% { opacity: .7; transform: scale(.94); } }
  @keyframes zz { 0% { opacity: 0; transform: translate(0, 0); } 20% { opacity: 1; } 100% { opacity: 0; transform: translate(14px, -34px); } }
  @keyframes twinkle { 50% { transform: scale(.3); opacity: .3; } }
  @keyframes flick { to { transform: scale(.9, 1.12) skewX(4deg); } }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes float { 50% { transform: translateY(-3px); } }
  @keyframes eshadow { 50% { transform: scale(.86); opacity: .7; } }
  @keyframes nudge { 0%, 74%, 100% { transform: rotate(0); } 80% { transform: rotate(-4deg); } 87% { transform: rotate(3deg); } 93% { transform: rotate(-1.2deg); } }
  @keyframes beat { 0%, 46%, 100% { opacity: .8; transform: scale(1); } 10% { opacity: 1; transform: scale(1.1); } 18% { opacity: .88; transform: scale(1.03); } 27% { opacity: 1; transform: scale(1.08); } }
  @keyframes shine { 50% { transform: rotate(10deg) scale(1.06); } }
  @keyframes sheen { 0%, 62% { transform: translateX(0); } 100% { transform: translateX(200px); } }
  @keyframes glint { 0%, 72%, 100% { transform: scale(1); opacity: .95; } 82% { transform: scale(1.5); opacity: 1; } 90% { transform: scale(.55); opacity: .6; } }
  @keyframes rise { 0% { opacity: 0; transform: translateY(6px) scale(.6); } 25% { opacity: .95; } 70% { opacity: .6; } 100% { opacity: 0; transform: translateY(-22px) scale(1); } }
  @keyframes surge { 0%, 100% { opacity: .9; transform: scale(1.05); } 50% { opacity: 1; transform: scale(1.3); } }
  @keyframes eflash { 45% { opacity: .95; } 100% { opacity: 1; } }
  @keyframes burst { 0% { opacity: 0; transform: scale(.35); } 25% { opacity: 1; } 100% { opacity: 0; transform: scale(1.45); } }
  @keyframes flare { 40% { opacity: 1; transform: scale(1.25); } 100% { opacity: 0; transform: scale(1.5); } }
  @keyframes wobble { 0%, 60%, 100% { transform: rotate(0); } 70% { transform: rotate(-5deg); } 80% { transform: rotate(4deg); } 90% { transform: rotate(-2deg); } }
  @keyframes rock { 25% { transform: rotate(-7deg); } 75% { transform: rotate(7deg); } }
  @keyframes shake { 25% { transform: rotate(-9deg) translateY(-2px); } 75% { transform: rotate(9deg); } }
  @keyframes pop { to { transform: scale(1.35); opacity: 0; } }
</style>
