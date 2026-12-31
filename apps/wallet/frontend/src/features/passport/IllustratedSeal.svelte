<script lang="ts">
  import { stampDay, type IllustratedStamp } from './achievements.ts';
  import OrienverseArt from './OrienverseArt.svelte';
  import MakerArt from './MakerArt.svelte';
  import EncounterArt from './EncounterArt.svelte';
  let { stamp }: { stamp: IllustratedStamp } = $props();
  const id = $props.id();
  const issued = $derived('earnedAt' in stamp && stamp.earnedAt != null ? stampDay(stamp.earnedAt) : undefined);
  const caption = $derived(issued ?? stamp.caption);
  const oval = $derived(stamp.shape === 'oval');
  const longLabel = $derived(stamp.label.length >= 12);
  // A continuous cut edge around the postage stamps, including the corners.
  const side = 'q6 5 12 0'.repeat(10);
  const end = 'q-5 6 0 12'.repeat(9);
  const scallops = 'M-60 -60' + side + 'l6 6' + end + 'l-6 6' +
    'q-6-5-12 0'.repeat(10) + 'l-6-6' + 'q5-6 0-12'.repeat(9) + 'Z';
</script>

{#snippet star(x: number, y: number, size = 1)}
  <path class="ink" transform="translate({x} {y}) scale({size})" d="M0-7L1.8-1.7L6 0L1.8 1.7L0 7L-1.8 1.7L-6 0L-1.8-1.7Z"/>
{/snippet}
{#snippet water(y: number, width: number)}
  <path transform="translate(0 {y}) scale({width/64} 1)" d="M-32 0q4-4 8 0t8 0t8 0t8 0t8 0t8 0t8 0t8 0" stroke-width="1.8"/>
{/snippet}

<svg aria-hidden="true" viewBox="-72 -72 144 144" color={stamp.ink} stroke="currentColor" fill="none"
  font-family="ui-monospace,monospace" font-weight="bold" text-anchor="middle">
  {#if stamp.shape === 'round' || oval}
    <g transform={oval ? 'scale(1 .84)' : undefined}>
      <circle r="66" stroke-width="3.5"/>
      <circle r="61.5" stroke-width="1.2"/>
      <circle r="43" stroke-width="1.8"/>
      <circle r="46" stroke-width="1.8" stroke-dasharray="1 5" stroke-linecap="round"/>
      <path id="{id}-upper" d="M-49 0A49 49 0 0 1 49 0" stroke="none"/>
      <path id="{id}-lower" d="M-58 0A58 58 0 0 0 58 0" stroke="none"/>
      <g class="ink">
        <text font-size={stamp.key === 'clock' ? 12 : 13.5} letter-spacing={stamp.key === 'clock' ? 1 : 1.65}><textPath href="#{id}-upper" startOffset="50%">{stamp.label}</textPath></text>
        <text font-size="12.5" letter-spacing="1.45"><textPath href="#{id}-lower" startOffset="50%">{caption}</textPath></text>
      </g>
      {@render star(-54,0)}{@render star(54,0)}
      {#each [-1,1] as x}
        {#if stamp.key !== 'clock'}<path d="M{x*51}-12L{x*48}-21" stroke-width="1.7"/>{/if}
        <path d="M{x*51} 12L{x*48} 21" stroke-width="1.7"/>
      {/each}
    </g>
  {:else if stamp.shape === 'arch'}
    <path d="M-56 59V-7A56 56 0 0 1 56-7V59Z" stroke-width="3.6"/>
    <path d="M-51 54V-7A51 51 0 0 1 51-7V54ZM-51 34H51" stroke-width="1.6"/>
    <path id="{id}-arch" d="M-36-7A36 36 0 0 1 36-7" stroke="none"/>
    <g class="ink">
      <text font-size={stamp.key === 'story' ? 12 : 14} letter-spacing={stamp.key === 'story' ? .95 : stamp.label.length > 7 ? 1.3 : 3}><textPath href="#{id}-arch" startOffset="50%">{stamp.label}</textPath></text>
      <text y="49" font-size={issued ? 12 : 13.5} letter-spacing={issued ? .7 : 1.3}>{caption}</text>
    </g>
    {@render star(-39,-15,.85)}{@render star(39,-15,.85)}
  {:else if stamp.shape === 'hexagon'}
    <path d="M-40-60H40L67 0L40 60H-40L-67 0Z" stroke-width="3.6"/>
    <path d="M-37-55H37L62 0L37 55H-37L-62 0ZM-45-35H45M-45 35H45" stroke-width="1.6"/>
    <path d="M-42-31H42M-42 31H42" stroke-dasharray="2 3" stroke-width="1.6"/>
    <g class="ink" font-size="13.4" letter-spacing="1.4">
      <text y="-40" textLength="75" lengthAdjust="spacingAndGlyphs">{stamp.label}</text>
      <text y="50" font-size={issued ? 10.2 : 13.4} letter-spacing={issued ? .55 : 1.4}>{caption}</text>
    </g>
    {@render star(-50,0,.85)}{@render star(50,0,.85)}
  {:else}
    {#if stamp.shape === 'scalloped'}
      <path d={scallops} stroke-width="3" stroke-linejoin="round"/>
      <rect x="-59" y="-53" width="118" height="106" stroke-width="1.6"/>
      <path d="M-59-34H59M-59 34H59" stroke-width="2"/>
    {:else}
      <path d="M-64-56H64V-11A11 11 0 0 0 64 11V56H-64V11A11 11 0 0 0-64-11Z" stroke-width="3.6"/>
      <path d="M-59-51H59V-15Q40 0 59 15V51H-59V15Q-40 0-59-15ZM-59-33H59M-59 33H59" stroke-width="1.5"/>
      <path d="M-44-32V32M44-32V32" stroke-width="1.7" stroke-dasharray="3 3"/>
    {/if}
    <g class="ink" letter-spacing="1.45">
      <text y="-38" font-size={longLabel ? 12.5 : 14}
        letter-spacing={longLabel ? 1 : 1.45}>{stamp.label}</text>
      <text y="47.5" font-size="12.5" letter-spacing={issued && stamp.shape === 'scalloped' ? .65 : 1.45}>{caption}</text>
    </g>
    {#if stamp.key === 'film'}
      {#each [-1,1] as side}
        {#each [-23,-10,3,16] as y}
          <rect class="ink" x={side*38 - 2.5} {y} width="5" height="7" rx="1"/>
        {/each}
      {/each}
    {:else if stamp.key === 'carnival'}
      {#each [-1,1] as side}
        {@render star(side*44,-42,.77)}
        {#if !issued}{@render star(side*44,42,.77)}{/if}
      {/each}
    {:else if stamp.key === 'snapshot' || stamp.key === 'voice'}
      {@render star(-49,-21,.64)}{@render star(49,21,.64)}
    {/if}
  {/if}

  <g stroke-width="2" stroke-linejoin="round" stroke-linecap="round">
    {#if stamp.key === 'words'}
      <!-- A folded letter, nib, and a trail of wet ink. -->
      <g transform="rotate(-10 -6 8)">
        <path d="M-32-13H-4M-32-13V18H17V12M-31-12L-13 3M-31 17L-19 6M-29 22H14" stroke-width="2.7"/>
        <path d="M-27-8H-13M-26-4H-17M-22 12Q-18 5-16 10T-11 9L-7 10"/>
      </g>
      <g transform="rotate(43 5 -3)">
        <path class="ink" d="M-3-31H13V-13H-3ZM-6-10H16V-5H-6Z"/>
        <path d="M-5-2H15L12 8L5 22L-2 8ZM5 7V20" stroke-width="2.6"/>
        <circle class="ink" cx="5" cy="5" r="2.6"/>
      </g>
      <path d="M-15 29Q-8 24 2 29T20 27"/>
      {@render star(-15,-25,.86)}{@render star(31,7,.76)}
    {:else if stamp.key === 'reply'}
      <!-- Paired swallows, one calling back to the other. -->
      <path d="M-38 9Q0 17 38 9M-32 15Q0 21 32 15" stroke-width="1.5"/>
      {#each [-1,1] as side}
        <g transform="scale({side} 1)">
          <path class="ink" d="M2-6L9-10Q11-20 19-16Q23-14 23-8L29 4L36 16L29 13L30 21L18 8Q7 7 8-5Z"/>
          <path class="cut" d="M10-5Q17-4 19 4Q12 4 10-5Z"/>
          <circle class="cut" cx="14" cy="-12" r="1.4"/>
          <path d="M16 6L14 12M20 7L19 12M25-14L30-17M28-9L34-10"/>
          <path d="M20-5L25 5" stroke="#faf4df" stroke-width="1.3"/>
        </g>
      {/each}
      {@render star(0,-22,.84)}
      <path d="M-7 24H7"/>
    {:else if stamp.key === 'snapshot'}
      <g transform="translate(25 -11) rotate(11)">
        <path d="M-9-17H20V9H-9ZM-4 4L3-6L8-1L14-9L18 4Z"/>
        <circle class="ink" cx="-2" cy="-11" r="2.4"/>
      </g>
      <path d="M-40 13H25M-37-14H-25V10H-37ZM-24-11L-8-6V6L-24 10ZM-7-9H10V10H-7Z" stroke-width="3"/>
      {#each [-21,-17,-13] as x}<path d="M{x}-8V8"/>{/each}
      <circle cx="2" cy="0" r="6" stroke-width="2.5"/><circle class="ink" cx="2" r="2.6"/>
      <path d="M-30-16V-22H-18M-15 15L-30 29M-15 15V29M-15 15L1 29M13 22H33M20 27H30" stroke-width="2.6"/>
      {@render star(-5,-22,.86)}
    {:else if stamp.key === 'hatch'}
      {#each Array(9) as _, i}
        <path transform="rotate({i*18-72} 0 -6)" d="M0-17V-{i%2 ? 26 : 31}" stroke-width="2.4"/>
      {/each}
      <path class="ink" d="M-9-6A9 9 0 0 1 9-6Z"/>
      <path d="M-20 0L-12 6L-5-1L2 7L11-2L20 1C22 30-22 30-20 0Z" stroke-width="3"/>
      <path class="ink" d="M-15 8Q-12 19 1 18Q-8 19-15 8ZM23-12L29-18L34-8ZM-33-6L-25-14L-24-4Z"/>
      <path d="M-13-3L-17-10L-12-16M-28 14H-23M24 14H30M-15 25H15M-7 29H7"/>
      {@render star(29,4,.82)}{@render star(-29,5,.6)}
    {:else if stamp.key === 'help'}
      <path d="M-29-11Q-16-15-16-28Q-16-15-4-11Q-7-4-16-4T-29-11ZM-18-3L-21 12M-14-3L-12 8M-32 13H-7M-29 18H-7M-22 23H-6" stroke-width="2.4"/>
      <path d="M-34-4Q-34-28-19-22M-28-26Q-19-31-17-21M-12-23Q-4-31 4-21M-27 3V6M-5-2V1"/>
      <g transform="translate(11 14) rotate(17)">
        <path class="ink" d="M-12-9H12V10H-12ZM-11-5L-24-10L-25-7L-11 3ZM-28-13L-24-11L-27-5L-31-8Z"/>
        <path d="M-8-10C-8-26 9-26 9-10M12-6Q25-7 17 2L12 6" stroke-width="2.7"/>
        <path d="M-8-5H8M-8 6H8" stroke="#faf4df" stroke-width="1.5"/>
      </g>
      <path d="M-19 29H16M-9 33H9"/>
      {@render star(22,-17)}
    {:else if stamp.key === 'voice'}
      <!-- A brass speaking horn and a folded ballot. -->
      <g transform="translate(-4 -2) rotate(-17)">
        <path class="ink" d="M-16-6H-6Q7-7 19-17V17Q7 7-6 6H-16ZM-21-4H-18V4H-21Q-27 0-21-4ZM-15 7H-8L-5 21H-12Z"/>
        <path d="M-8-5V5M-2-3Q7-4 15-9M-1 3L14 7" stroke="#faf4df" stroke-width="2.2"/>
        <path d="M21-17Q26-17 26 0T21 17ZM-6 7Q0 15-6 14" stroke-width="2.5"/>
        <path d="M30-6L36-10M31 0H39M30 6L36 10" stroke-width="2.5"/>
      </g>
      <g transform="translate(23 18) rotate(12)">
        <path d="M-10-9H6L10-5V9H-10ZM5-9V-4H10" stroke-width="2.2"/>
        <path d="M-5 0L-1 4L5-3" stroke-width="3"/>
      </g>
      {@render star(-28,-15,1.08)}{@render star(-34,17,.68)}{@render star(-14,-21,.54)}
    {:else if stamp.key === 'spark'}
      <path d="M-14-14H14L9-20H-9ZM-12-10H12L15 12H-15ZM-16 17H16L19 23H-19ZM-7-21A7 7 0 0 1 7-21" stroke-width="2.5"/>
      <path class="ink" d="M1-8C3-1-8 0-6 7Q0 14 6 7Q9 3 5-2L3 2Z"/>
      {#each [-1,1] as side}
        <g transform="scale({side} 1)">
          <path d="M22 19L23 6L29 0L32 9L26 21ZM28 19L36 9L41 11L35 19ZM20-6L26-10M18-13L22-17M19 0H23"/>
        </g>
      {/each}
      <path d="M-33 25H-23M23 25H33"/>
    {:else if stamp.key === 'together'}
      <path class="ink" d="M-36-4Q0 1 36-4L26 9H-26Z"/>
      {#each [-15,0,15] as x}
        <g transform="translate({x} 0)">
          <circle class="ink" cx="-3" cy="-15" r="4"/>
          <path d="M-8-4L-6-10H1L5-6M-6-6L9 14" stroke-width="3"/>
          <path d="M-1 1L5 9" stroke="#faf4df" stroke-width="1.5"/>
          <path class="ink" d="M6 13L10 10L16 17L11 19Z"/>
        </g>
      {/each}
      {@render water(20,48)}{@render water(26,32)}
      <path d="M-28-12H-36M24-12H36M-8-25H8"/>
    {:else if stamp.key === 'film'}
      {#each [-20,-1] as x}
        <g transform="translate({x} -14)">
          <circle r="9" stroke-width="2.6"/><circle class="ink" r="1.6"/>
          {#each Array(5) as _, i}<circle class="ink" cy="-5" r="1.7" transform="rotate({i*72})"/>{/each}
        </g>
      {/each}
      <path class="ink" d="M-29-3H7V15H-29ZM9 2L16-3V15L9 10Z"/>
      <path d="M-23 2H-13M-23 6H-13M-23 10H-13" stroke="#faf4df" stroke-width="1.7"/>
      <path d="M-12 16L-21 26M-9 16L0 26M19-4L31-12M19 16L31 23M-22 26H1" stroke-width="2.6"/>
      {@render star(26,4,.86)}{@render star(17,-17,.7)}
    {:else if stamp.series === 'encounters'}
      <EncounterArt {stamp}/>
    {:else if stamp.series === 'makers'}
      <MakerArt {stamp}/>
    {:else}
      <OrienverseArt {stamp}/>
    {/if}
  </g>
</svg>

<style>
  svg { display:block; width:100%; aspect-ratio:1; }
  .ink { fill:currentColor; stroke:none; }
  .cut { fill:#faf4df; stroke:none; }
</style>
