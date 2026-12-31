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
{:else if stamp.key === 'tokens'}
  <!-- Three struck arcade tokens, with a star on the front one. -->
  {#each [-1,1] as side}
    <g transform="translate({side*21} -6) rotate({side*24})">
      <circle r="17.5" stroke-width="2.7"/>
      <circle r="13.5" stroke-dasharray="1 4"/>
      <path class="ink" d="M-7-8H7V-4H11V7H6V3H-6V7H-11V-4H-7ZM-6-4V0H-2V-4ZM2-4V0H6V-4Z" fill-rule="evenodd"/>
    </g>
  {/each}
  <g transform="translate(0 8)">
    <circle r="20.5" stroke-width="2.6" fill="#faf4df"/>
    <circle r="16.5" stroke-width="1.6"/>
    <path class="ink" d="M0-14L4-4L14-4L6 3L9 12L0 7L-9 12L-6 3L-14-4H-4Z"/>
  </g>
  {@render star(0,-22,.85)}{@render star(31,19)}{@render star(-31,19)}
{:else if stamp.key === 'owl'}
  <!-- An owl keeps its place in an open book. -->
  <path class="ink" d="M-19-26L-9-21Q0-25 9-21L19-26L17-14Q23 0 12 12L0 16L-12 12Q-23 0-17-14Z"/>
  {#each [-1,1] as side}
    <g transform="scale({side} 1)">
      <circle class="cut" cx="8" cy="-10" r="7.6"/>
      <circle class="ink" cx="8" cy="-10" r="4.5"/>
      <circle class="cut" cx="6.6" cy="-12" r="1.5"/>
      <path d="M4 2L7 4L10 2M12-1L15-3M13 3L10 8" stroke="#faf4df" stroke-width="1.7"/>
      <path d="M0 16Q14 7 33 10V22Q17 20 0 28ZM0 28Q16 24 36 26V13" stroke-width="2.4"/>
      <path d="M6 18Q16 14 28 14M26 18H20" stroke-width="1.5"/>
    </g>
  {/each}
  <path class="cut" d="M-3-4L0-6L3-4L0 1Z"/>
  <path class="ink" d="M15 15L21 14V30L18 27L15 30Z"/>
  {@render star(27,-5,.86)}{@render star(-27,-5,.86)}{@render star(0,-30,.6)}
{:else if stamp.key === 'moth'}
  <!-- Umbramoth's two eyespots, as in the Farfauna Field Log. -->
  {#each [-1,1] as side}
    <g transform="scale({side} 1)">
      <path d="M0-20Q15-28 36-23V19Q16 14 0 24ZM0 27Q21 20 40 24V-17" stroke-width="2.4"/>
      <path class="ink" d="M2-6Q11-19 28-18L26-5Q24 0 11 0Q22 2 18 12Q9 15 3 3ZM0-9Q5-8 1 13H0Z"/>
      <circle class="cut" cx="16" cy="-8.5" r="4.3"/>
      <circle class="ink" cx="16" cy="-8.5" r="2.1"/>
      <circle class="cut" cx="13" cy="7" r="1.7"/>
      <path d="M1-9Q2-14 6-16M24 6H31M23 11H30M46-5V8" stroke-width="1.6"/>
      {@render star(48,-19,.74)}{@render star(48,19,.74)}
    </g>
  {/each}
  <circle class="ink" cy="-8" r="3.4"/>
{:else if stamp.key === 'curtain'}
  <!-- A cut-paper stage and the little door at the end of Act IV. -->
  <path d="M-36 20V-20H36V20M-36 20H36M-39 25H39" stroke-width="2.6"/>
  {#each [-1,1] as side}
    <g transform="scale({side} 1)">
      <path class="ink" d="M0-19H35V19H22Q22 8 28 1Q19-1 14-10Q6-10 0-19Z"/>
      <path d="M24-19Q24-10 29-5M6-19Q12-14 19-14M26 3H35M31 7L29 17" stroke="#faf4df" stroke-width="1.6"/>
      <path d="M16 16V8M20 16V12"/>
    </g>
  {/each}
  <path d="M-10 19V5A10 10 0 0 1 10 5V19Z" stroke-width="2.3"/>
  <path class="ink" d="M-7 4Q-4-1 4 1V19H-7ZM-9-22L-13-28L-5-25L0-30L5-25L13-28L9-22Z"/>
  <circle class="cut" cy="10" r="1.6"/>
  {@render star(-17,2,.76)}{@render star(17,2,.76)}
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
