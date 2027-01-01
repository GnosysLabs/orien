<script lang="ts">
  import type { OrienverseStamp } from './achievements.ts';
  let { stamp }: { stamp: OrienverseStamp } = $props();
</script>

{#snippet star(x: number, y: number, size = 1)}
  <path class="ink" transform="translate({x} {y}) scale({size})"
    d="M0-7L1.6-1.6L6 0L1.6 1.6L0 7L-1.6 1.6L-6 0L-1.6-1.6Z"/>
{/snippet}

{#snippet fir(x: number, y: number, scale: number)}
  <path class="ink" transform="translate({x} {y}) scale({scale})"
    d="M0-31L-6-18H-3L-9-9H-5L-11-2H-1.6V2H1.6V-2H11L5-9H9L3-18H6Z"/>
{/snippet}

{#snippet blossom(x: number, y: number, scale: number)}
  <g transform="translate({x} {y}) scale({scale})">
    {#each Array(5) as _, i}
      <circle class="ink" cy="-3.2" r="2.5" transform="rotate({72*i})"/>
    {/each}
    <circle class="cut" r="1.4"/>
  </g>
{/snippet}

{#if stamp.key === 'local' || stamp.key === 'regular' || stamp.key === 'legend'}
  <!-- The same cottage, ridge and footpath at three stages of care. -->
  <path d="M-56 16Q-36 11-25 15T4 16Q25 10 56 16M-55 21Q-28 16-14 21M18 20Q36 16 54 21M-47 25H-25M24 24H43" stroke-width="1.8"/>
  <path d="M-3 15C-18 23 13 21 0 30M3 15C-7 18 20 21 11 30" stroke-width="1.7"/>
  <path d="M-18 14V-1L-1-14L16-1V13" stroke-width="2.6"/>
  <path class="ink" d="M-24 1L-1-19L10-10V-16H16V-5L22 1H15L-1-12L-17 1ZM-6 15V7A4 4 0 0 1 2 7V15Z"/>
  <circle cx="-1" cy="-5" r="2.3" class="ink"/>
  <path d="M7 3H13V10H7ZM10 3V10M7 6.5H13" stroke-width="1.4"/>
  {#if stamp.key === 'local'}
    <path class="ink" d="M-16 1H-8V13H-16Z"/>
    <path d="M-14 4H-10V9H-14Z" class="cut"/>
    <path class="ink" d="M-34-27A11 11 0 1 0-21-13Q-36-11-34-27Z"/>
    {@render star(-17,-21,.62)}{@render star(37,-19,.73)}
    {@render fir(31,14,1)}{@render fir(46,14,.7)}{@render fir(-44,13,.61)}
    <path d="M14-20q-5-4 3-5t7-4M-55 8L-33-4L-22-1"/>
  {:else if stamp.key === 'regular'}
    <path d="M-15 3H-9V10H-15ZM-12 3V10M-15 6H-9" stroke-width="1.4"/>
    <path d="M-33 13Q-38 5-33-9M-35 3L-44-6M-33-1L-24-9M-34-7L-41-14M-33-7L-30-17" stroke-width="3"/>
    {@render blossom(-47,-9,1)}{@render blossom(-40,-18,1.25)}{@render blossom(-29,-20,1.3)}
    {@render blossom(-21,-11,1)}{@render blossom(-33,-10,1.1)}{@render blossom(-51,4,.59)}
    <path d="M21-21q5-3 9 2q3-6 9-5M30-11q4-2 7 2q3-5 7-4M25 6V14M34 4V13M43 6V13M21 8H48"/>
    {@render blossom(52,1,.74)}
  {:else}
    {#each Array(6) as _, i}
      <path d="M-55 {-13-i*3}Q-43 {-4-i*3}-25 {-10-i*3}T7 {-12-i*2}T36 {-12-i*3}L56 {-24-i}"
        stroke-width={i % 2 ? 1.2 : 2.3} opacity={1-i*.08}/>
    {/each}
    {@render fir(-46,16,.9)}{@render fir(-32,16,.62)}{@render fir(34,14,.95)}{@render fir(48,15,.63)}
    {@render star(-16,-24,.82)}{@render star(19,-25,.57)}{@render star(49,-6,.82)}
    <path class="ink" d="M-16 1H-8V13H-16Z"/><path class="cut" d="M-14 4H-10V9H-14Z"/>
  {/if}
{:else if stamp.key === 'family'}
  <g transform="translate(0 1)">
    <!-- Two branches curl around a clutch of eggs. -->
    {#each [-1,1] as side}
      <g transform="scale({side} 1)">
        <path d="M-8 24Q22 15 29 0L35-14M20 11L37 3M27 3L23-12" stroke-width="2.5"/>
        <path class="ink" d="M29 0Q26-13 37-17Q39-6 29 0ZM25 4Q14-4 22-14Q28-8 25 4ZM25 9Q29 1 40 3Q36 11 25 9Z"/>
        <path d="M0 9Q15 10 22 1Q15 22-6 15M1 6L19 8M-4 11L12 13M0 17L10 20"/>
      </g>
    {/each}
    <path d="M-15 4C-24-16-8-16-6 4M-6 3C-10-25 11-25 6 3M6 3C11-15 21-10 15 4" stroke-width="2.5"/>
    <path d="M-3-7L0-4L3-8M-20 0Q-4 7 20 0"/>
    {@render star(-14,-18,.68)}{@render star(14,-18,.68)}{@render star(0,-26,.73)}
  </g>
{:else if stamp.key === 'builder'}
  <!-- Lighthouse, observatory dome, and the fountain in the square. -->
  <path class="ink" d="M-34 13L-30-13H-20L-16 13ZM-32-20L-25-27L-18-20ZM-33-16H-17V-12H-33Z"/>
  <path d="M-29-19V-15M-21-19V-15M-36-7L-40-5M-17-23L-10-28"/>
  <path d="M-31-3L-20-8M-32 6L-19 0" stroke="#faf4df" stroke-width="2.6"/>
  <path d="M12 13V-8A12 12 0 0 1 36-8V13ZM10-6H38M17 13V1H22V13M29 0V5" stroke-width="2.5"/>
  <path class="ink" d="M21-18L32-27L36-22L24-14Z"/>
  <path d="M-35 15H-12M12 15H35M-13 1H11Q-1 14-13 1ZM-1 7V15M-8 15H6M-14 18H12M-18 21H16"/>
  <path d="M-1-2V-15M-2-9Q-11-20-13-8M0-9Q7-20 8-8M-13-4V-3M8-4V-3"/>
  <path d="M-25 26H25M-16 31H16" stroke-width="2.4"/>
  {@render star(3,-27,.91)}
{:else if stamp.key === 'split'}
  <path class="ink" d="M-44 18L-27-5L-22 0L-10-19L-5-11L-15 4L-6 5L-14 18ZM0 18L19-6L24-2L28-7L44 18Z"/>
  <path d="M-36 14L-27 3L-21 9L-13-5M7 15L20 1L25 7L29 4L36 15" stroke="#faf4df" stroke-width="2.2"/>
  <path class="ink" d="M7-28H22L5-8H17L-9 24L0 0H-10Z"/>
  <path d="M-36 23H-17M0 23H33M-22-13L-29-19M-29-9L-36-11M26-12L34-17M-14-21L-16-26" stroke-width="2.5"/>
{:else if stamp.key === 'rewind'}
  <path d="M-17-28H17M-17 28H17M-15-22C-15-7-4-6-4 0S-15 6-15 22H15C15 7 4 6 4 0S15-7 15-22Z" stroke-width="2.9"/>
  <path class="ink" d="M-12-19H12Q8-8 0-8T-12-19ZM-12 19L0 12L12 19ZM-37 2L-26 15L-20 0ZM37-2L26-15L20 0Z"/>
  <path d="M-26 6Q-32-8-21-21M26-6Q32 8 21 21" stroke-width="2.8"/>
  <path d="M0 8V-4" stroke-dasharray="1 4" stroke-width="2.6"/>
  {@render star(-22,22,.65)}{@render star(22,-22,.65)}
{:else if stamp.key === 'checkpoint'}
  <!-- Keystone arch with the last checkpoint visible through it. -->
  <path d="M-32 18V-1A32 32 0 0 1 32-1V18M-24 18V-1A24 24 0 0 1 24-1V18" stroke-width="2.6"/>
  {#each Array(9) as _, i}
    <path d="M0-24V-32" transform="rotate({i*22.5-90} 0 -1)"/>
  {/each}
  <path class="ink" d="M-6-35H6L4-22H-4ZM-38 16H-18V21H-38ZM18 16H38V21H18ZM-12 7A12 12 0 0 1 12 7Z"/>
  <path d="M-36 1H-20M20 1H36M-35 11H-22M22 11H35M-14 11H14M-10 15H10M-41 25H41M-32 29H32" stroke-width="2.6"/>
  {#each Array(7) as _, i}
    <path d="M0-9V-13" transform="rotate({i*24-72} 0 7)" stroke-width="2.4"/>
  {/each}
{:else if stamp.key === 'carnival'}
  <path d="M-33 0Q-9-5 0-16Q9-5 33 0ZM-29 3V23H29V3M-34 26H34M-5-13L6-27M5-13L-6-27" stroke-width="2.4"/>
  <path class="ink" d="M6-28L21-24L1-20ZM-6-28L-21-24L-1-20ZM-1-14L-6 0H-17ZM1-14L6 0H17ZM-29 2H-22V23H-29ZM-14 2H-8L-12 23H-17ZM29 2H22V23H29ZM14 2H8L12 23H17ZM0 3L9 23H-9Z"/>
  <path d="M-30 2q5 8 10 0t10 0t10 0t10 0t10 0t10 0"/>
  {@render star(-29,-16,.9)}{@render star(29,-16,.9)}
{/if}

<style>
  .ink { fill:currentColor; stroke:none; }
  .cut { fill:#faf4df; stroke:none; }
</style>
