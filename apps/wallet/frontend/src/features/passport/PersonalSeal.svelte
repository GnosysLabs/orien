<script lang="ts">
  import PersonalArt from './PersonalArt.svelte';
  import { inks, countries, type Design } from './personal.ts';

  let { design, name, proof = false }: { design: Design; name: string; proof?: boolean } = $props();
  const id = $props.id();
  const curved = $derived(design.shape === 'Round' || design.shape === 'Oval');
  const hex = $derived(design.shape === 'Hexagon');
  const top = $derived(name.toUpperCase());
  const bottom = $derived(design.motto.trim().toUpperCase() || 'ORIEN NETWORK');
  const country = $derived(countries.find(item => item.code === design.country)?.name.toUpperCase());
  const region = $derived(country && country.length > 15 ? design.country : country);
  const edge = 'q7 7 14 0'.repeat(15);
  const perforation = 'M-105-112' + edge + 'l7 7' + 'q-7 7 0 14'.repeat(15) + 'l-7 7'
    + 'q-7-7-14 0'.repeat(15) + 'l-7-7' + 'q7-7 0-14'.repeat(15) + 'Z';
  // Leave room for wide characters and the stars at both ends of each arc.
  function size(text: string, maximum: number, width: number) {
    const units = Array.from(text).reduce((n,c) => n + (/^[ -~]$/.test(c) ? .74 : 1.15), 0);
    return Math.min(maximum, width / Math.max(1, units));
  }
</script>

{#snippet star(x: number, y: number, scale = 1)}
  <path class="solid" transform="translate({x} {y}) scale({scale})" d="M0-10L2-2L10 0L2 2L0 10L-2 2L-10 0L-2-2Z"/>
{/snippet}

<svg viewBox="-126 -126 252 252" color={inks[design.ink]} fill="none" stroke="currentColor"
  text-anchor="middle" role="img" aria-label={[name, design.picture, country, bottom].filter(Boolean).join(' · ')}>
  {#if proof}
    <filter id="{id}-grain" color-interpolation-filters="sRGB">
      <feTurbulence type="fractalNoise" baseFrequency=".72" numOctaves="3" result="paper"/>
      <feColorMatrix in="paper" type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  3 0 0 0 -.32"/>
      <feComposite in="SourceGraphic" operator="in"/>
    </filter>
  {/if}
  <g filter={proof ? 'url(#' + id + '-grain)' : undefined} transform={design.shape === 'Oval' ? 'scale(1 .78)' : undefined}>
    {#if curved}
      <circle r="119" stroke-width="4.6"/>
      <circle r="112.5" stroke-width="1.6"/>
      <circle r="85" stroke-width="2.4"/>
      <circle r="80" stroke-width="2.4" stroke-dasharray=".6 5.38" stroke-linecap="round"/>
      <path id="{id}-name" d="M-91 0A91 91 0 0 1 91 0" stroke="none"/>
      <path id="{id}-motto" d="M-105 0A105 105 0 0 0 105 0" stroke="none"/>
      <text font-size={size(top,22,238)}><textPath href="#{id}-name" startOffset="50%">{top}</textPath></text>
      <text font-size={size(bottom,17,269)}><textPath href="#{id}-motto" startOffset="50%">{bottom}</textPath></text>
      {#each [-1,1] as side}
        {@render star(side*99,0)}
        {#each [-1,1] as sign}
          <circle class="solid" cx={side*97.6} cy={sign*15} r="2.2"/>
        {/each}
        {#if top.length < 11}
          <path transform="scale({side} 1)" d="M96-23A99 99 0 0 0 88-45M91-22A94 94 0 0 0 85-40" stroke-width="1.9"/>
        {/if}
      {/each}
    {:else}
      {#if hex}
        <path d="M-78-104H78L120 0L78 104H-78L-120 0Z" stroke-width="4.6"/>
        <path d="M-74-98H74L113 0L74 98H-74L-113 0Z" stroke-width="1.8"/>
      {:else}
        {#if design.shape === 'Postage'}
          <path d={perforation} stroke-width="3.8" stroke-linejoin="round"/>
        {:else}
          <rect x="-117" y="-104" width="234" height="208" rx="10" stroke-width="4.6"/>
        {/if}
        <rect x="-104" y="-98" width="208" height="196" stroke-width="1.9"/>
      {/if}
      <path d={hex ? 'M-86-68H86M-86 68H86' : 'M-104-68H104M-104 68H104'} stroke-width="2.6"/>
      <path d="M-86-62H86M-86 62H86" stroke-width="2" stroke-dasharray="2 4"/>
      <text y="-82" dy=".32em" font-size={size(top,22,hex ? 146 : 195)}>{top}</text>
      <text y="84" dy=".32em" font-size={size(bottom,18,hex ? 146 : 195)}>{bottom}</text>
      {#each [-1,1] as side}
        {@render star(86*side,0)}
        <path d="M{86*side}-16V-39M{86*side} 16V39" stroke-width="1.8"/>
      {/each}
    {/if}
    <g transform={curved ? country ? 'translate(0 -11) scale(.86)' : 'scale(1)' :
      country ? 'translate(0 -10) scale(.71)' : 'scale(.85)'}>
      <PersonalArt picture={design.picture}/>
    </g>
    {#if region}
      <text y={curved ? 59 : 55} font-size={size(region,12,curved ? 100 : 142)}>{region}</text>
    {/if}
  </g>
</svg>

<style>
  svg { display:block; width:100%; aspect-ratio:1; overflow:visible; }
  text, .solid { fill:currentColor; stroke:none; }
  text { font-family:ui-monospace,monospace; font-weight:700; letter-spacing:.115em; }
</style>
