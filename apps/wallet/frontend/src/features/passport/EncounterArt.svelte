<script lang="ts">
  import type { EncounterStamp } from './achievements.ts';
  let { stamp }: { stamp: EncounterStamp } = $props();
</script>

{#snippet star(x: number, y: number, s = 1)}
  <path class="ink" transform="translate({x} {y}) scale({s})" d="M0-7Q1-1 6 0Q1 1 0 7Q-1 1-6 0Q-1-1 0-7Z"/>
{/snippet}

{#snippet heart(x: number, y: number, s = 1)}
  <path class="ink" transform="translate({x} {y}) scale({s})" d="M0 6C-13-3-5-10 0-5C5-10 13-3 0 6Z"/>
{/snippet}

{#if stamp.key === 'exchange'}
  <!-- Two letters passing one another, each with a pair of wings. -->
  {#each [-1,1] as direction}
    <g transform="scale({direction} 1) translate(-16 {direction*12}) rotate({direction*12})">
      <path class="ink" d="M-18-8Q-26-7-36-12Q-36-5-30-3Q-29 3-24 4Q-23 9-18 9Z"/>
      <path d="M-19-1L-30-3M-19 4L-25 3" stroke="#faf4df" stroke-width="1.5"/>
      <rect x="-15" y="-10" width="31" height="21" rx="1.5" stroke-width="2.5"/>
      <path d="M-14-9L0 2L15-9M-14 10L-5-1M15 10L6-1"/>
      <circle class="ink" cy="2" r="4.2"/>
      <path d="M-1 .7L1 2.8" stroke="#faf4df" stroke-width="1.4"/>
    </g>
    <path transform="scale({direction})" d="M8 17Q39 33 49 8" stroke-dasharray="1.5 4.5"/>
    {@render star(34*direction,8*direction,.85)}
    {@render star(5*direction,27*direction,.56)}
  {/each}
{:else if stamp.key === 'bottle'}
  <!-- A compass rose suspended in a corked bottle. -->
  <g transform="translate(-6 1) rotate(48)">
    <path class="ink" d="M-5-42H5L4-35H-4ZM-9-35H9V-30H-9Z"/>
    <path d="M-6-28V-20C-6-14-20-17-20-6V15Q-20 20-15 20H15Q20 20 20 15V-6C20-17 6-14 6-20V-28M-6-25H6" stroke-width="2.6"/>
    <circle cy="3" r="13" stroke-width="1.8"/>
    <path class="ink" transform="translate(0 3) rotate(-22)" d="M0-12L3-3L10 0L3 3L0 12L-3 3L-10 0L-3-3Z"/>
    <circle class="cut" cy="3" r="2"/>
    <path d="M-16-4V6M16 9V14" stroke-width="1.7"/>
  </g>
  <path d="M-32 18q4-4 8 0t8 0t8 0t8 0t8 0t8 0t8 0t8 0M-26 25q4-4 8 0t8 0t8 0M4 25q4-4 8 0t8 0t8 0M-13 32q4-4 8 0t8 0t8 0"/>
  {@render star(-15,-24,1.2)}{@render star(-28,-17,.6)}{@render star(26,4,.95)}
  <path d="M-4-31q3-1 5 3q3-4 7-2"/>
{:else if stamp.key === 'globe'}
  <g transform="translate(-5 3) rotate(-11) scale(.94)">
    <circle r="28" stroke-width="2.8"/>
    <path d="M-27-5Q0 6 27-5M-23-16Q0-9 23-16M-22 17Q0 24 22 17M-3-27Q-28-4-3 27M3-27Q27-4 3 27" stroke-width="1.3"/>
    <path class="ink" d="M-25-11L-15-21L-9-20L-4-14L-10-10L-12-5L-17-4L-12 3L-9 3L-7 1L2 6L-5 16L-10 21L-11 11L-15 6L-14 3L-21-2ZM2-21L10-25L16-22L10-16L13-12L19-13L26-8L26-4L18-4L15 1L11-5L6-5L1-10L5-14ZM0-3L9-2L14 5L9 16L5 16L3 9L-3 4Z"/>
  </g>
  <path d="M-31-2C-56 29 3 16 23-7" stroke="#faf4df" stroke-width="5"/>
  <path d="M-31-2C-56 29 3 16 23-7" stroke-width="2.1" stroke-dasharray="3 4"/>
  <g transform="translate(26 -15) rotate(26)">
    <path d="M-2-3Q0-24 2-3L12 3V6L2 3L1 10L5 13H-5L-1 10L-2 3L-12 6V3Z" stroke="#faf4df" stroke-width="3" fill="currentColor" paint-order="stroke"/>
  </g>
  {@render star(25,20)}{@render star(-24,-25,.72)}{@render star(9,-35,.55)}
{:else if stamp.key === 'friends'}
  <!-- A year apart, two postmarks linked by a sprig of olive. -->
  {#each [-1,1] as side}
    <g transform="translate({side*17} -4) rotate({side*15})">
      <circle r="15" stroke-width="2.3"/>
      <circle r="11.5" stroke-dasharray="1 3.5" stroke-width="1.7"/>
      {@render heart(0,1,.93)}
    </g>
    <g transform="scale({side} 1)">
      <path d="M-5 25Q17 22 30 10M4-21H10M33-9H37M35-4H39M34 1H37"/>
      <path class="ink" d="M9 22Q1 19 3 12Q10 14 9 22M18 18Q12 16 15 11Q20 13 18 18M12 22Q20 19 24 22Q18 27 12 22M23 16Q28 11 33 14Q28 19 23 16"/>
    </g>
  {/each}
  {@render star(0,-21,.76)}
{:else if stamp.key === 'signature'}
  <!-- A turned wooden stamp lifting off its fresh impression. -->
  <ellipse cx="5" cy="21" rx="29" ry="7.5" stroke-dasharray="2 3"/>
  <ellipse cx="5" cy="21" rx="22" ry="4.3" stroke-width="1.5"/>
  <g transform="translate(-4 -3) rotate(-14)">
    <path class="ink" d="M-8 4Q-4-3-10-12C-22-33 20-35 11-13Q5-4 8 4Z"/>
    <path d="M-7-18Q-8-24 1-24M-5-13L-3-9" stroke="#faf4df" stroke-width="2.4"/>
    <path d="M-11 1H11V5H-11ZM-19 5H19L25 10H-25ZM-25 10V15H25V10" stroke-width="2.6"/>
    <path class="ink" d="M-22 15H22V18H-22Z"/>
  </g>
  {@render star(20,-15,1.25)}{@render star(29,-4,.66)}{@render star(-26,-4,.85)}
{:else if stamp.key === 'dedication'}
  <!-- A fountain pen and a letter closed with a heart. -->
  <g transform="rotate(-12)">
    <path d="M-31-15H9V23H-31ZM-24-6H-3M-24 0H-9M-24 6H-15M-24 16Q-20 7-17 15T-7 13" stroke-width="2.4"/>
    <circle cx="4" cy="20" r="11" fill="#faf4df" stroke-width="2.6"/>
    <path class="ink" d="M-4 29L-6 37L0 34L4 37L5 31M7 31L11 37L14 32H19L13 26Z"/>
    {@render heart(4,20,.83)}
  </g>
  <g transform="translate(15 -12) rotate(33)">
    <path class="ink" d="M-6-19Q0-25 6-19V-3H-6Z"/>
    <path d="M-7-3H7V1H-7ZM-4 1L-7 10L0 23L7 10L4 1M0 23V12" fill="#faf4df"/>
    <circle class="ink" cy="10" r="2.3"/>
    <path d="M-3-16V-8" stroke="#faf4df"/>
  </g>
  {@render star(-13,-25,.85)}{@render star(30,6,.72)}
{:else if stamp.key === 'circle'}
  <!-- Five friends holding hands around a star. -->
  {#each Array(5) as _, i}
    <g transform="rotate({i*72})">
      <circle class="ink" cy="-30" r="5.3"/>
      <path class="ink" d="M-7-13Q-7-23 0-23Q7-23 7-13L0-10Z"/>
      <path d="M-13-18Q0-26 13-18" stroke-width="3.5"/>
      <circle class="ink" cx="13" cy="-18" r="2.8"/>
      {@render star(21,-28,.58)}
    </g>
  {/each}
  {@render star(0,0,1.18)}
{:else if stamp.key === 'album'}
  <!-- A clothbound album with little impressions and a ribbon. -->
  <path d="M0-17Q-14-25-32-20V17Q-14 13 0 22Q14 13 32 17V-20Q14-25 0-17ZM0-17V22M-37-16V22Q-17 19-4 26H4Q17 19 37 22V-16" stroke-width="2.5"/>
  <path class="ink" d="M19-20V-6L24-11L28-8V-21Z"/>
  <g transform="translate(-16 -6) rotate(12)">
    <rect x="-9" y="-9" width="18" height="18" stroke-dasharray="3 2"/>
    {@render star(0,0,.95)}
    <path d="M-8 14H7M-6 18H3" stroke-width="1.6"/>
  </g>
  <circle cx="16" cy="4" r="9.5" stroke-width="2.4"/>
  {@render heart(16,4,.78)}{@render star(10,-12,.74)}{@render star(-1,-26,.7)}
{:else if stamp.key === 'telescope'}
  <path d="M-29-15L-18-30L-5-23L7-33L14-20" stroke-width="1.6"/>
  {#each [[-29,-15],[-5,-23],[7,-33],[14,-20]] as [x,y]}
    <circle class="ink" cx={x} cy={y} r="2.6"/>
  {/each}
  {@render star(-18,-30,.9)}{@render star(29,-19,.85)}{@render star(-31,9,.73)}
  <path class="ink" d="M-17-15A9 9 0 1 0-7-6Q-17-5-17-15Z"/>
  <g transform="translate(8 3) rotate(-28)">
    <path class="ink" d="M-14-5L15-9V9L-14 5ZM17-11H22V11H17ZM-26-3H-16V3H-26ZM-30-5H-27V5H-30Z"/>
    <path d="M-9-5V5M9-8V8" stroke="#faf4df" stroke-width="2"/>
  </g>
  <circle class="ink" cx="8" cy="11" r="4"/>
  <path d="M8 12L-4 32M8 12V34M8 12L20 30M-29 24L-25 20L-18 28M-19 27L-16 24L-10 30M24 20L30 13L34 17" stroke-width="2.5"/>
{/if}

<style>
  .ink { fill:currentColor; stroke:none; }
  .cut { fill:#faf4df; stroke:none; }
</style>
