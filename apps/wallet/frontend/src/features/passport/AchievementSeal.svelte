<script lang="ts">
  import type { Achievement } from './achievements.ts';
  import IllustratedSeal from './IllustratedSeal.svelte';

  let { stamp }: { stamp: Achievement } = $props();
  const id = $props.id();
  const rectangular = $derived(stamp.key === 'streak' || stamp.key === 'collector' || stamp.key === 'holder');
</script>

{#snippet star(x: number, y: number, scale = 1)}
  <path transform="translate({x} {y}) scale({scale})" fill="currentColor" stroke="none"
    d="M0-7L1.5-1.5L6 0L1.5 1.5L0 7L-1.5 1.5L-6 0L-1.5-1.5Z"/>
{/snippet}

{#snippet waves(y: number, count: number)}
  {#each Array(count) as _, i}
    <path d="M{-35 + 3*i} {y + i*3.6}q4-3 8 0t8 0t8 0t8 0t8 0t8 0t8 0t8 0" stroke-width="1.4"/>
  {/each}
{/snippet}

{#if 'shape' in stamp}
  <IllustratedSeal {stamp}/>
{:else}
<svg aria-hidden="true" viewBox="-72 -72 144 144" color={stamp.ink} stroke="currentColor" fill="none"
  stroke-width="1" font-family="ui-monospace,monospace" font-weight="bold" text-anchor="middle">
  {#if rectangular}
    <rect x="-65" y="-61" width="130" height="122" rx="12" stroke-width="3.5"/>
    <rect x="-60" y="-56" width="120" height="112" rx="7" stroke-width="1.4"/>
    <path d="M-60-36H60M-60 36H60" stroke-width="2"/>
    <path d="M-49-30V-13M-49 13V30M49-30V-13M49 13V30" stroke-width="1.6"/>
    {@render star(-49,0)}{@render star(49,0)}
    <g fill="currentColor" stroke="none" font-size="14">
      <text y="-41" letter-spacing="2">{stamp.label}</text>
      <text y="51" letter-spacing="1.3">{stamp.caption}</text>
    </g>
  {:else}
    <circle r="66" stroke-width="3.3"/>
    <circle r="61.5" stroke-width="1.2"/>
    <circle r="43" stroke-width="1.7"/>
    {#each Array(24) as _, i}
      <circle cy="-46" r="1.05" transform="rotate({i*15})" stroke="none" fill="currentColor"/>
    {/each}
    {@render star(-54,0)}{@render star(54,0)}
    <path id="{id}-top" d="M-49 0A49 49 0 0 1 49 0" stroke="none"/>
    <path id="{id}-bottom" d="M-58 0A58 58 0 0 0 58 0" stroke="none"/>
    <g fill="currentColor" stroke="none">
      <text font-size="13.4" letter-spacing="1.6"><textPath href="#{id}-top" startOffset="50%">{stamp.label}</textPath></text>
      <text font-size="12" letter-spacing="1.4"><textPath href="#{id}-bottom" startOffset="50%">{stamp.caption}</textPath></text>
    </g>
  {/if}

  <g stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7">
    {#if stamp.key === 'early'}
      {#each Array(21) as _, i}
        <path d="M0-15V-{i % 2 ? 27 : 34}" transform="rotate({i*9-90})" stroke-width={i % 2 ? 1.1 : 2.1}/>
      {/each}
      <path class="solid" d="M-13 0a13 13 0 0 1 26 0Z M-38-3L-29-9L-18-1L-13 1L-6 7H-38Z M39-6L28-13L16-4L14-5L2 7H39Z"/>
      <path d="M-38-8L-29-14L-14-4M9-1L27-18L38-11M-36 10H36M-32 14H-1L-15 18H-30M34 14H9L-5 18H28M-26 22H12L-1 26H-22M23 22H18L9 26H20M-16 30H-5L-10 33M4 30H15" stroke-width="2"/>
      <path d="M-5 3H3M-8 36H8"/>
    {:else if stamp.key === 'bughunter'}
      {#each [-1,1] as side}
        <g transform="translate(0 1) scale({side} 1)">
          <path d="M5-21Q6-32 14-34M11-11L20-17L22-27M15-2L26-5L33-13M14 10L25 16L27 26" stroke-width="2.5"/>
          <path class="solid" d="M1-4Q19-9 14 15Q11 28 1 31ZM1-17Q10-19 13-8L1-6Z"/>
          <path d="M4 0Q7 10 4 23M8-1Q12 7 8 17" stroke="#f8f2dc" stroke-width="1.5"/>
          <circle class="solid" cx="14" cy="-34" r="1.8"/>
          <path d="M21 5L34 8M19 9L29 13M17 16L20 21M20-10L28-16" stroke-width="1.3"/>
        </g>
      {/each}
      <circle class="solid" cy="-20" r="5"/>
      {@render star(-28,-21,.8)}{@render star(29,21,.65)}
    {:else if stamp.key === 'streak'}
      <path class="solid" d="M-36-3L-23-20L-18-17L-7-29L6-19L14-23L35-3L20-9L12-14L5-10L-7-20L-15-9L-22-13Z"/>
      <path d="M-33 9L-21-7L-14-4M12-6L18-9L34 7M-27 15L-19 7M24 8L29 13M-18 19V-1L-11-9H11L18-1V19M-24 21H24" stroke-width="3.6"/>
      <path class="solid" d="M-13 18V2L-9-4H9L13 2V18Z"/>
      <g fill="#f8f2dc" stroke="#f8f2dc">
        <path d="M-2 1H2L4 9L0 12L-4 9Z"/>
        {#each Array(7) as _, i}
          <path d="M0 0V-3" transform="translate(0 7) rotate({i*360/7}) translate(0 -7)" stroke-width="1.5"/>
        {/each}
      </g>
      <path d="M-6 21L-19 31M6 21L19 31M-10 25H10M-14 29H14M-8 33H8" stroke-width="2"/>
    {:else if stamp.key === 'verified'}
      <path class="solid" d="M-38 0Q0-20 38 0V15H23C22-8-22-8-23 15H-38Z"/>
      <path d="M-38-4Q0-24 38-4M-33-6V-14M-19-11V-19M0-14V-22M19-11V-19M33-6V-14M-31 18H31" stroke-width="2.2"/>
      <circle cy="-26" r="5" stroke-width="2"/>
      {@render waves(22,3)}
    {:else if stamp.key === 'referrer'}
      <path class="solid" d="M-34-17Q-19-16-5-4L-16-29Q3-19 8-6Q20-11 24-6L36-5L23-1Q19 6 8 7L-22 21L-13 7L-37 9L-16 1Z"/>
      <path d="M-29-22L-12-14M-7-30L7-17M-34 15L-27 14" stroke-width="1.6"/>
      <circle class="solid" cx="21" cy="4" r="1.8"/>
      <path transform="rotate(-10)" d="M0 10H26V27H0ZM1 11L13 20L25 11" stroke-width="2.2"/>
      {@render waves(31,1)}
    {:else if stamp.key === 'collector'}
      <path d="M-25 17V-9A25 25 0 0 1 25-9V17ZM-31 22H31M-26 27H26M-15 32H15" stroke-width="2.6"/>
      <path class="solid" d="M-18-4L-10-13L-6-4ZM-4-4L0-13L5-4ZM7-4L10-13L18-4ZM-17-2H-7L-2 13ZM-5-2H5L0 14ZM7-2H17L2 13Z"/>
      {@render star(-12,-20,.65)}{@render star(11,-19,.45)}
    {:else if stamp.key === 'team'}
      <path class="solid" d="M-33 12H34L23 23H-19ZM-22-10L-9-18L-10 5L-28 5Q-19 0-22-10ZM-4-21L11-27L10-10L-5-7ZM-5-4L11-7L10 6L-9 6ZM17-11L29 5H17Z"/>
      <path d="M-8 11V-22M13 11V-30M-2-23V-31M-2-30L6-27L-2-25M16-15L32 9M-34 9H34"/>
      {@render waves(27,2)}
    {:else if stamp.key === 'validator'}
      <path class="solid" d="M-14 19L-10-7H10L14 19H7L6 9H-6L-7 19ZM-14-19L0-29L14-19ZM-15-11H15V-7H-15ZM-38-24L-14-16V-14L-38-10ZM38-24L14-16V-14L38-10Z"/>
      <path d="M-9-19V-10M9-19V-10M0-19V-10M0-29V-34M-34 16L-24 10L-14 18H17L27 12L34 15M-30 21H30" stroke-width="2.3"/>
      <path d="M-11 5L11-2M-12 13L12 5" stroke="#f8f2dc" stroke-width="3"/>
      {@render waves(26,2)}
    {:else if stamp.key === 'holder'}
      <circle r="34" stroke-width="3.5"/>
      <circle r="26" stroke-width="1.5"/>
      {#each Array(16) as _, i}
        <circle class="solid" cy="-30" r="1.5" transform="rotate({i*22.5})"/>
      {/each}
      <circle r="18" stroke-width="3"/>
      <circle class="solid" r="6"/>
      {#each Array(5) as _, i}
        <path d="M0-4V-18" transform="rotate({i*72})" stroke-width="3.3"/>
      {/each}
      {@render star(29,-25,.8)}
    {/if}
  </g>
</svg>
{/if}

<style>
  svg { display:block; width:100%; aspect-ratio:1; }
  .solid { fill:currentColor; stroke:none; }
</style>
