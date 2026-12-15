<script lang="ts">
  import { onMount } from 'svelte';
  import { drawEgg, drawOrien, type Mood, type Stage } from './orien.ts';

  // An Orien drawn from its seed, alive: it bobs, blinks and breathes.
  // Without a seed it's still an egg. `close` is the small face for lists.
  // `size` is the width; the box is as tall as the drawing, so nothing it
  // draws spills onto the text below it.
  let { seed, stage, mood, size = 120, close = false, eat = false, hop = false, egg = 'idle', label }: {
    seed?: number | null; stage?: Stage; mood?: Mood; size?: number; close?: boolean; eat?: boolean; hop?: boolean;
    egg?: string; label?: string;
  } = $props();
  const still = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  const markup = $derived(seed == null ? drawEgg(egg) : drawOrien(seed, { stage, mood, eat, close, still }));
  // The egg is drawn 120 × 150, the whole Orien 200 × 210 and its face square.
  const tall = $derived(seed == null ? 150 / 120 : close ? 1 : 210 / 200);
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

<span class="creature" class:blink class:hop class:close class:still role={label ? 'img' : undefined} aria-label={label}
  aria-hidden={label ? undefined : 'true'} style:width={size + 'px'} style:height={size * tall + 'px'}>{@html markup}</span>

<style>
  .creature { display: inline-grid; grid-template: 100% / 100%; flex: none; place-items: center; }
  .creature :global(svg) { display: block; width: 100%; height: 100%; overflow: visible; }
  .close :global(svg) { overflow: hidden; }
  .creature :global(.pet .bod) { transform-box: view-box; transform-origin: 100px 190px; animation: bob 2.6s ease-in-out infinite; }
  .creature :global(.pet.Baby .bod) { animation-duration: 1.7s; }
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
  .creature :global(.egg .eb) { transform-box: view-box; transform-origin: 60px 140px; }
  .creature :global(.egg.idle .eb) { animation: wobble 3.2s ease-in-out infinite; }
  .creature :global(.egg.w1 .eb) { animation: wobble .9s ease-in-out infinite; }
  .creature :global(.egg.w2 .eb) { animation: rock .45s ease-in-out infinite; }
  .creature :global(.egg.w3 .eb) { animation: shake .2s linear infinite; }
  .creature :global(.egg.pop .eb) { animation: pop .35s ease-in forwards; }
  .creature :global(.egg .ck) { stroke-dasharray: 160; stroke-dashoffset: 160; transition: stroke-dashoffset .5s; }
  .creature :global(.egg:is(.w2, .w3, .pop) .ck1), .creature :global(.egg:is(.w3, .pop) .ck2) { stroke-dashoffset: 0; }
  .creature :global(.egg .eglow) { transform-box: fill-box; transform-origin: center; animation: glow 2.6s ease-in-out infinite; }
  .still :global(*) { animation: none !important; transition: none !important; }
  @keyframes bob { 0%, 100% { transform: translateY(0) scale(1, 1); } 50% { transform: translateY(-6px) scale(.985, 1.02); } }
  @keyframes breathe { 50% { transform: scale(1.025, .975); } }
  @keyframes hop { 30% { transform: translateY(-26px) scale(.95, 1.06); } 60% { transform: translateY(0) scale(1.06, .94); } }
  @keyframes chomp { to { transform: scaleY(.25); } }
  @keyframes glow { 50% { opacity: .7; transform: scale(.94); } }
  @keyframes zz { 0% { opacity: 0; transform: translate(0, 0); } 20% { opacity: 1; } 100% { opacity: 0; transform: translate(14px, -34px); } }
  @keyframes twinkle { 50% { transform: scale(.3); opacity: .3; } }
  @keyframes flick { to { transform: scale(.9, 1.12) skewX(4deg); } }
  @keyframes wobble { 0%, 60%, 100% { transform: rotate(0); } 70% { transform: rotate(-5deg); } 80% { transform: rotate(4deg); } 90% { transform: rotate(-2deg); } }
  @keyframes rock { 25% { transform: rotate(-7deg); } 75% { transform: rotate(7deg); } }
  @keyframes shake { 25% { transform: rotate(-9deg) translateY(-2px); } 75% { transform: rotate(9deg); } }
  @keyframes pop { to { transform: scale(1.35); opacity: 0; } }
</style>
