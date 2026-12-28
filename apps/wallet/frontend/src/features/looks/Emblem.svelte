<script lang="ts">
  // An emblem: a star sign, planet, element or solid drawn in a thin hexagon,
  // in its own colour. The living ones move.
  import { display } from '../../preferences.svelte.ts';
  import type { Item } from './looks.ts';
  let { item, size = 22 }: { item: Item; size?: number } = $props();
  const { lookName } = display();
  const label = $derived(lookName(item.label));
  const glyphs: Record<string, string> = {
    aries: 'M12 17v-6.6M12 10.4c0-2.2-1.2-3.5-2.8-3.5-1.5 0-2.4 1.4-1.8 2.9M12 10.4c0-2.2 1.2-3.5 2.8-3.5 1.5 0 2.4 1.4 1.8 2.9',
    taurus: 'M7.2 7.2c.8 2.4 2.6 3.6 4.8 3.6s4-1.2 4.8-3.6M15.1 14a3.1 3.1 0 1 1-6.2 0 3.1 3.1 0 1 1 6.2 0',
    gemini: 'M7.8 7.6c2.8 1 5.6 1 8.4 0M7.8 16.4c2.8-1 5.6-1 8.4 0M10.2 8.3v7.4M13.8 8.3v7.4',
    cancer: 'M10.8 10.1a1.7 1.7 0 1 1-3.4 0 1.7 1.7 0 1 1 3.4 0M16.6 13.9a1.7 1.7 0 1 1-3.4 0 1.7 1.7 0 1 1 3.4 0M9.1 8.4c2.4-1.7 5.4-1.3 7.3.8M14.9 15.6c-2.4 1.7-5.4 1.3-7.3-.8',
    leo: 'M11 14.4a2 2 0 1 1-4 0 2 2 0 1 1 4 0M10.7 13.4c-1-1.9-1.2-3.8.2-5.2 1.5-1.4 4-1 4.6 1 .6 2-.8 3.6-1 5.4-.2 1.5.6 2.5 2 2.3',
    virgo: 'M7.4 9.2V16M7.4 10.3c.3-1.7 2.7-1.7 2.7.2V16M10.1 10.5c.3-1.9 2.7-1.9 2.7.2v3.5c0 2.1 1.6 2.7 3.4 1.2M12.8 12c1.4-1.4 3.6-.9 3.6.8 0 1.4-1 2.6-2.6 3.4',
    libra: 'M7 16.6h10M7 13.6h3.3a2.8 2.8 0 1 1 3.4 0H17',
    scorpio: 'M7.4 9.2V16M7.4 10.3c.3-1.7 2.7-1.7 2.7.2V16M10.1 10.5c.3-1.9 2.7-1.9 2.7.2v5c0 .9.5 1.3 1.3 1.3h2.6M15.4 15.8l1.2 1.2-1.2 1.2',
    sagittarius: 'M7.4 16.6 16.6 7.4M11.6 7.4h5v5M9 11.6l3.4 3.4',
    capricorn: 'M6.9 8.6c1 0 1.6.8 1.8 2l1 5.4 1.6-6c.4-1.4 1.4-2 2.4-1.6M12.8 9.8c.2 2.6.6 4.4 1.6 5.6 1 1.2 2.6 1 2.8-.4.2-1.4-1.2-2.2-2.4-1.6-1.4.7-2 2.4-3.4 3.4',
    aquarius: 'M7 11l2-1.6 2 1.6 2-1.6 2 1.6 2-1.6M7 15l2-1.6 2 1.6 2-1.6 2 1.6 2-1.6',
    pisces: 'M8.4 7.4c2 2.6 2 6.6 0 9.2M15.6 7.4c-2 2.6-2 6.6 0 9.2M9.6 12h4.8',
    // Planets, by their astronomical symbols.
    sun: 'M16.4 12a4.4 4.4 0 1 1-8.8 0 4.4 4.4 0 1 1 8.8 0M12.8 12a.8.8 0 1 1-1.6 0 .8.8 0 1 1 1.6 0',
    moon: 'M15 7.2a4.9 4.9 0 1 0 0 9.6 6.2 6.2 0 0 1 0-9.6z',
    mercury: 'M14.6 11.4a2.6 2.6 0 1 1-5.2 0 2.6 2.6 0 1 1 5.2 0M9.7 6.4a2.5 2.5 0 0 0 4.6 0M12 14v4.4M10 16.4h4',
    venus: 'M15.1 9.6a3.1 3.1 0 1 1-6.2 0 3.1 3.1 0 1 1 6.2 0M12 12.7v5.7M9.8 16h4.4',
    mars: 'M13.6 13.6a3.1 3.1 0 1 1-6.2 0 3.1 3.1 0 1 1 6.2 0M12.7 11.4l3.9-3.9M13.2 7.4h3.4v3.4',
    jupiter: 'M8 9.4c0-1.6 1.2-2.5 2.5-2.5 1.7 0 2.6 1.5 1.9 3L8.8 14.6h8.4M14.6 7.2v10.4',
    saturn: 'M9.4 6.6v8.2M7.8 8.2h3.4M9.4 11.8c.8-1.4 2.2-2.1 3.5-1.9 1.6.3 2.4 1.9 1.6 3.4l-1 2c-.6 1.2-.2 2.3 1.3 2.3',
    uranus: 'M14.2 15.2a2.2 2.2 0 1 1-4.4 0 2.2 2.2 0 1 1 4.4 0M12 13V6.6M9.8 8.8 12 6.6l2.2 2.2M12.5 15.2a.5.5 0 1 1-1 0 .5.5 0 1 1 1 0',
    neptune: 'M12 7v11M9.6 15.6h4.8M7.8 7.4c0 3 1.8 4.9 4.2 4.9s4.2-1.9 4.2-4.9M7 8.4l.8-1 .8 1M15.4 8.4l.8-1 .8 1M11.2 8l.8-1 .8 1',
    pluto: 'M14 8.8a2 2 0 1 1-4 0 2 2 0 1 1 4 0M8.2 8.6c0 2.4 1.7 4.2 3.8 4.2s3.8-1.8 3.8-4.2M12 12.8v5.4M9.8 16h4.4',
    // The four classical elements, as alchemists drew them.
    fire: 'M12 6.6 17.4 16H6.6z',
    water: 'M12 17.4 6.6 8h10.8z',
    air: 'M12 6.6 17.4 16H6.6zM8.6 12.6h6.8',
    earth: 'M12 17.4 6.6 8h10.8zM8.6 11.4h6.8',
    // The five Platonic solids and the star tetrahedron, as wireframes.
    tetrahedron: 'M12 6.2 17.8 16.4H6.2zM12 6.2v7M6.2 16.4 12 13.2l5.8 3.2',
    cube: 'M12 6.2 17 9.1v5.8L12 17.8l-5-2.9V9.1zM12 12v5.8M12 12 7 9.1M12 12l5-2.9',
    octahedron: 'M12 5.6 17.6 12 12 18.4 6.4 12zM6.4 12l4.2 1.8 7-1.8M10.6 13.8 12 5.6M10.6 13.8 12 18.4',
    dodecahedron: 'M12 6.2 17.6 10.3 15.5 16.9H8.5L6.4 10.3zM12 9.6l2.5 1.8-1 2.9h-3l-1-2.9zM12 6.2v3.4M17.6 10.3l-3.1 1.1M15.5 16.9l-2-2.6M8.5 16.9l2-2.6M6.4 10.3l3.1 1.1',
    icosahedron: 'M12 5.8 17.4 8.9v6.2L12 18.2l-5.4-3.1V8.9zM12 8.8l3.1 5.2H8.9zM12 5.8v3M17.4 8.9 12 8.8M17.4 8.9 15.1 14M17.4 15.1 15.1 14M12 18.2l3.1-4.2M12 18.2 8.9 14M6.6 15.1 8.9 14M6.6 8.9 8.9 14M6.6 8.9l5.4-.1',
    merkaba: 'M12 5.6 17.8 15.6H6.2zM12 18.4 6.2 8.4h11.6z',
  };
  const glyph = $derived(item.glyph ?? '');
  const living = $derived(item.id.startsWith('living-'));
</script>

<svg class="emblem" viewBox="0 0 24 24" width={size} height={size} role="img" aria-label={label}
  style:color={item.tone} style:filter="drop-shadow(0 0 {Math.max(2, size / 5)}px {item.tone}66)">
  <title>{label}</title>
  <path d="M12 1.6 21.2 6.9v10.2L12 22.4l-9.2-5.3V6.9z" fill="currentColor" fill-opacity=".09" stroke="currentColor" stroke-opacity=".5" stroke-width="1"/>
  <path d="M12 1.6v1.6M12 20.8v1.6" stroke="currentColor" stroke-opacity=".5" stroke-width="1"/>
  {#if !living}
    <path d={glyphs[glyph]} fill="none" stroke="currentColor" stroke-width={item.id.startsWith('solid-') ? 1.1 : 1.5}
      stroke-linecap="round" stroke-linejoin="round"/>
  {:else if glyph === 'orbit'}
    <circle cx="12" cy="12" r="5.6" fill="none" stroke="currentColor" stroke-opacity=".35" stroke-width=".8" stroke-dasharray="1.4 1.2"/>
    <circle cx="12" cy="12" r="2.6" fill="currentColor" fill-opacity=".25" stroke="currentColor" stroke-width="1.3"/>
    <g class="spin"><circle cx="12" cy="6.4" r="1.25" fill="#fff"/><path d="M12 6.4a5.6 5.6 0 0 0-4.6 2.4" fill="none" stroke="#fff" stroke-opacity=".5" stroke-width="1" stroke-linecap="round"/></g>
  {:else if glyph === 'pulsar'}
    <g class="spin fast"><path d="M12 12 10.7 4.2h2.6zM12 12l1.3 7.8h-2.6z" fill="currentColor" fill-opacity=".7"/></g>
    <circle class="beat" cx="12" cy="12" r="2" fill="#fff"/>
    <circle cx="12" cy="12" r="3.2" fill="none" stroke="currentColor" stroke-width=".9"/>
  {:else if glyph === 'comet'}
    <g class="fly">
      <path d="M14.6 9.4 6.8 17.2" stroke="currentColor" stroke-opacity=".35" stroke-width="2.6" stroke-linecap="round"/>
      <path d="M14.6 9.4 9.4 14.6" stroke="currentColor" stroke-opacity=".7" stroke-width="1.6" stroke-linecap="round"/>
      <circle cx="15" cy="9" r="1.7" fill="#fff"/>
    </g>
  {:else if glyph === 'eclipse'}
    <circle class="corona" cx="12" cy="12" r="5.4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-dasharray=".6 1.1"/>
    <circle cx="12" cy="12" r="4" fill="currentColor"/>
    <circle class="moon" cx="12" cy="12" r="4.1" fill="#04080c" stroke="currentColor" stroke-opacity=".35" stroke-width=".4"/>
  {/if}
</svg>

<style>
  .emblem { flex: none; display: inline-block; vertical-align: middle; overflow: visible; }
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) .emblem {
    filter: brightness(.62) saturate(1.5) !important;
  }
  .spin, .beat, .fly, .corona, .moon { transform-box: view-box; transform-origin: 12px 12px; }
  .spin { animation: spin 3.4s linear infinite; }
  .spin.fast { animation-duration: 1.6s; }
  .beat { animation: beat 1.6s ease-in-out infinite; }
  .fly { animation: fly 2.8s cubic-bezier(.3, .1, .6, 1) infinite; }
  .corona { animation: spin 12s linear infinite, glow 5s ease-in-out infinite; }
  .moon { animation: pass 5s ease-in-out infinite; }
  /* In a chat, each message keeps its own time (looks.css). */
  .spin, .beat, .fly, .corona, .moon { animation-delay: var(--look-beat, 0s); }
  @keyframes spin { to { transform: rotate(1turn); } }
  @keyframes beat { 0%, 100% { opacity: 1; transform: scale(1); } 50% { opacity: .55; transform: scale(.7); } }
  @keyframes fly { 0% { transform: translate(-6px, 6px); opacity: 0; } 20% { opacity: 1; } 75% { opacity: 1; } 100% { transform: translate(4px, -4px); opacity: 0; } }
  @keyframes pass { 0% { transform: translateX(-8px); opacity: 0; } 15%, 85% { opacity: 1; } 40%, 60% { transform: translateX(0); } 100% { transform: translateX(8px); opacity: 0; } }
  @keyframes glow { 0%, 30%, 70%, 100% { opacity: .15; } 45%, 55% { opacity: 1; } }
  @media (prefers-reduced-motion: reduce) { .spin, .beat, .fly, .corona, .moon { animation: none; } }
</style>
