<script lang="ts">
  import type { MakerStamp } from './achievements.ts';
  let { stamp }: { stamp: MakerStamp } = $props();
</script>

{#snippet glint(x: number, y: number, size = 1)}
  <path class="ink" transform="translate({x} {y}) scale({size})" d="M0-7Q1-1 6 0Q1 1 0 7Q-1 1-6 0Q-1-1 0-7"/>
{/snippet}

{#snippet sun(x: number, y: number, size: number)}
  <g transform="translate({x} {y}) scale({size})">
    <circle class="ink" r="6"/>
    {#each Array(8) as _, i}
      <path transform="rotate({i*45})" d="M0-9V-12" stroke-width="2.3"/>
    {/each}
  </g>
{/snippet}

{#if stamp.key === 'poll'}
  <!-- Five folded votes funnel into a brass ballot box. -->
  {#each [[-28,-9,-28],[-15,-22,15],[0,-10,-9],[12,-28,34],[26,-12,20]] as [x,y,angle]}
    <g transform="translate({x} {y}) rotate({angle})">
      <rect x="-5.5" y="-6" width="11" height="12" rx=".8" stroke-width="1.8"/>
      <path d="M-2.8 0L-.5 2L3-2"/>
    </g>
  {/each}
  <path d="M-25 9L-19 1H19L25 9ZM-22 10V26H22V10M-18 30H18M-11 5H11" stroke-width="2.7"/>
  <path class="ink" d="M-19 12H-8V24H-19ZM8 12H19V24H8Z"/>
  <circle cx="0" cy="18" r="5"/>
  <circle class="ink" cy="18" r="1.8"/>
  <path d="M-32 4L-29 5M32 4L29 5M-32 14H-28M32 14H28"/>
  {@render glint(-2,-30,.85)}
{:else if stamp.key === 'story'}
  <!-- Quill and inkwell beside a curling manuscript. -->
  <g transform="translate(-1 5) scale(.87 .82)">
    <path d="M-37-4Q-43-11-35-14H-6Q-1-13-2-6L-6 19Q-6 25-12 25H-40Q-47 24-44 16H-14Q-17 24-11 25M-34-14Q-29-13-30-6L-34 15M-38-4H-31" stroke-width="2.4"/>
    <path d="M-24-6H-9M-25 0H-13M-26 9Q-23 3-20 8T-11 6" stroke-width="1.8"/>
    <path class="ink" d="M11 6H28L33 14V25H6V14ZM11 0H28V4H11Z"/>
    <path d="M12 12L10 16V20M14 22H25" stroke="#faf4df" stroke-width="2.2"/>
    <path class="ink" d="M18 0Q9-12 17-25L19-20L21-29Q25-34 32-34L31-20L25-16L30-16Q27-3 18 0Z"/>
    <path d="M17 1Q20-12 28-28" stroke="#faf4df" stroke-width="1.8"/>
    <path d="M15 3L19-6M-39 29H40" stroke-width="2.3"/>
    {@render glint(-10,-24,.82)}{@render glint(8,-13,1.06)}{@render glint(41,7,.66)}
  </g>
{:else if stamp.key === 'curator'}
  <!-- A picture light and a tiny landscape in a gilded frame. -->
  <path d="M-31-12H31V28H-31ZM-26-7H26V23H-26ZM-31-12L-26-7M31-12L26-7M-31 28L-26 23M31 28L26 23" stroke-width="2.5"/>
  <path class="ink" d="M-11-26Q0-34 11-26L15-22H-15ZM-4-20H4A4 4 0 0 1-4-20ZM-24 15L-12 1L0 13L11 5L24 16V21H-24Z"/>
  <circle cx="6" cy=".5" r="4" class="ink"/>
  <path d="M-20 16L-12 7L-9 11M-4 20Q3 14 11 17T23 19" stroke="#faf4df" stroke-width="1.7"/>
  {#each [-1,1] as side}
    <path transform="scale({side} 1)" d="M10-19L15-16M16-20L24-17M38-3V16M43 1V12"/>
    {@render glint(side*43,-18,.96)}{@render glint(side*41,24,.7)}
  {/each}
{:else if stamp.key === 'clock'}
  <!-- A full day in one dial, each notch an epoch. -->
  {#each Array(24) as _, i}
    <path transform="rotate({i*15})" d="M0-38V-{i%3 ? 35 : 32}" stroke-width={i%3 ? 1.9 : 3.2}/>
  {/each}
  <g transform="rotate(25)">
    <circle r="28.5" stroke-width="2.5"/>
    <path class="ink" d="M0-29A29 29 0 0 1 0 29Z"/>
    <g transform="rotate(-25 -13 0)">{@render sun(-13,0,.89)}</g>
    <path class="cut" d="M15-11A11 11 0 1 0 23 5A11 11 0 0 1 15-11ZM9 14L10 17L13 18L10 19L9 22L8 19L5 18L8 17ZM8-22L9-19L12-18L9-17L8-14L7-17L4-18L7-19Z"/>
  </g>
{:else if stamp.key === 'vein'}
  <!-- A shaft, three galleries and rails leading out of the hill. -->
  <path d="M-40-2L-24-20L-18-14L-6-27L8-13L20-21L39-2M-31-10L-24-7L-18-14M-13-19L-7-15L-2-19L3-16" stroke-width="2.5"/>
  <path class="ink" d="M-38 1H-12V-5H-5V26H-12V20H-31V15H-12V6H-38ZM-2 1H36V6H-2Z"/>
  <path d="M-28 6V15M-17 6V15M-25 20V26M-20 20V26M-36 26H-6M-1 26V17A13 13 0 0 1 25 17V26M25 14L36 10M27 20L37 17M29 26L34 24"/>
  <path class="ink" d="M4 20V17A8 8 0 0 1 20 17V20Z"/>
  <path d="M8 20L3 27M16 20L21 27M6 24H18" stroke-width="2.2"/>
  {@render glint(8,-23,.72)}{@render glint(-34,-21,.6)}
{:else if stamp.key === 'seasons'}
  <circle r="37" stroke-width="1.7"/>
  <path d="M0-36V36M-36 0H36"/>
  <path class="ink" d="M0-37A37 37 0 0 1 37 0H0ZM-37 0A37 37 0 0 0 0 37V0Z"/>
  <g transform="translate(-15 -15)">
    {#each Array(5) as _, i}
      <ellipse class="ink" cy="-6" rx="4.1" ry="5.6" transform="rotate({i*72})"/>
    {/each}
    <circle r="2.8" class="cut"/>
  </g>
  <g color="#faf4df">{@render sun(15,-15,.92)}</g>
  <path class="cut" d="M-22 22Q-29 9-6 6Q-6 28-22 22Z"/>
  <path d="M-22 22L-11 11M-17 17H-11M-15 15V11" stroke-width="1.65"/>
  <g transform="translate(15 15)">
    {#each Array(6) as _, i}
      <path transform="rotate({i*60})" d="M0 0V-11M-3-8L0-5L3-8" stroke-width="1.9"/>
    {/each}
  </g>
{:else if stamp.key === 'knots'}
  <!-- Four overhand knots on a single length of climbing rope. -->
  <g transform="rotate(-12)">
    <path d="M-27-10Q0-32 27-10M-27 10Q0 32 27 10" stroke-width="1.7" stroke-dasharray="1 4"/>
    <path d="M-33 13Q-39-11-17-11H17C40-11 40 11 17 11H-17Q-34 11-34-14" stroke-width="4.2"/>
    {#each [-14,14] as x}
      {#each [-11,11] as y}
        <g transform="translate({x} {y}) rotate(-30)">
          <path d="M-4-6Q-8-7-8-2V3Q-8 6-4 6H4Q8 6 8 2V-3Q8-6 4-6Z" class="ink"/>
          <path d="M-3-5Q-6 0-3 5M3-5Q0 0 3 5" stroke="#faf4df" stroke-width="1.7"/>
        </g>
      {/each}
    {/each}
    <path d="M-19 0H-9M9 0H19"/>
    {@render glint(0,0,.9)}
  </g>
{:else if stamp.key === 'pennant'}
  <g transform="rotate(-10)">
    <circle cx="-26" cy="-26" r="3.4" class="ink"/>
    <path d="M-26-23V23M-31 23H-20" stroke-width="3.4"/>
    <path class="ink" d="M-22-21C-2-30 14-10 38-7C14-2 0 14-22 10Z"/>
    <path d="M-18-18Q-10-21 0-17M-18 7Q-10 8 0 5M-19-12V1" stroke="#faf4df" stroke-width="1.4" stroke-dasharray="2 3"/>
    {#each [-11,1,13] as x}
      <path transform="translate({x} -6)" class="cut" d="M0-6L1.7-1.8H6L2.5 1L4 5L0 2.7L-4 5L-2.5 1L-6-1.8H-1.7Z"/>
    {/each}
  </g>
  <path d="M-11 21H21M-3 26H12M-1 16H27M-38-12L-35-10M-38-3H-34M-37 6L-33 4"/>
  {@render glint(27,-20,.88)}{@render glint(33,7,.68)}
{:else if stamp.key === 'anniversary'}
  <!-- Each irregular growth ring follows the same split in the wood. -->
  {@render sun(0,-21,1.07)}
  <path d="M-30-14L-22-9M-23-20L-17-15M30-14L22-9M23-20L17-15"/>
  <g transform="translate(0 10) rotate(-9)">
    {#each [1,.78,.56,.34] as scale}
      <path transform="scale({scale})" stroke-width={2.25/scale}
        d="M-33 0C-33-9-17-19-4-17S8-20 19-16Q35-10 33 0T19 15C11 18 10 23-3 22S-16 15-23 14Q-33 12-33 0Z"/>
    {/each}
    <circle r="3.4" class="ink" cy="1"/>
    <path d="M28-11L18-6L21-4L10 0M-24 14L-14 8" stroke-width="2.8"/>
  </g>
{/if}

<style>
  .ink { fill:currentColor; stroke:none; }
  .cut { fill:#faf4df; stroke:none; }
</style>
