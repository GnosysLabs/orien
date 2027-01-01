<script lang="ts">
  import type { Design } from './personal.ts';
  let { picture }: { picture: Design['picture'] } = $props();
</script>

{#snippet star(x: number, y: number, s = 1)}
  <path class="solid" transform="translate({x} {y}) scale({s})" d="M0-10Q1-1 8 0Q1 1 0 10Q-1 1-8 0Q-1-1 0-10Z"/>
{/snippet}
{#snippet bird(x: number, y: number, s = 1)}
  <path transform="translate({x} {y}) scale({s})" d="M-11-4Q-3-4 0 2Q4-5 12-5" stroke-width="3"/>
{/snippet}
{#snippet sea(y: number)}
  <g transform="translate(0 {y})">
    <path d="M-65 0H65M-53 7H-27M-19 7H22M30 7H55M-43 14H-4M6 14H39M-26 21H24" stroke-width="3"/>
    <path d="M-16 27H11M-66 6H-62M-37 21H-33M34 21H37" stroke-width="1.7"/>
  </g>
{/snippet}

<g fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
  {#if picture === 'Lighthouse'}
    <!-- A striped light on a rocky headland. -->
    <path class="solid" d="M-14-38L0-50L14-38ZM-19-20H19L15-14H-15ZM-10-32L-60-40L-65-19ZM10-32L60-40L65-19Z"/>
    <path d="M0-50V-59M-11-37H11V-21H-11ZM-17-21V-26M17-21V-26M-11-14L-17 31M11-14L17 31" stroke-width="3.8"/>
    <circle class="solid" cy="-29" r="4.3"/>
    <path class="solid" d="M-12-7L11-13L13-1L-14 7ZM-15 16L14 8L16 21L-16 29ZM-65 39L-47 29L-36 32L-27 24L-12 29L-1 25L19 30L32 23L50 32L59 34L65 39Z"/>
    <path d="M20 28V15L33 6L46 15V29M17 16L33 5L49 16M41 9V4M29 28V20H34V25"/>
    <path d="M-47 37L-39 34M-26 35L-19 32M-1 33L8 36M26 33L32 30" stroke="#faf4df" stroke-width="2"/>
    <path d="M-71 26H-53M-65 20H-58M-73 15H-64M52 25H69M55 20H74M59 15H71M-4-55H4" stroke-width="2"/>
    {@render bird(-40,2,.94)}{@render bird(-27,-8,.62)}{@render bird(35,-7,.7)}
    {@render star(-22,-51,.82)}{@render star(25,-52,.6)}{@render star(57,-2,.9)}
    {@render sea(39)}
  {:else if picture === 'Owl'}
    <path class="solid" d="M-44-52L-17-41Q0-46 17-41L44-52L36-22Q48 26 0 54Q-48 26-36-22Z"/>
    {#each [-1,1] as side}
      <g transform="scale({side} 1)">
        <circle class="light" cx="17" cy="-15" r="16.5"/>
        <circle class="solid" cx="17" cy="-15" r="10.5"/>
        <circle class="light" cx="14" cy="-18" r="3.4"/>
        <path stroke="#faf4df" d="M3-27Q12-36 26-35L34-40M7 9L12 13L17 9M0 19L5 23L10 19M0 33L4 36L8 33M27 4Q28 16 17 25"/>
        <path d="M0 47Q24 39 53 43M21 44Q32 30 49 25M23 43L31 53" stroke-width="4"/>
        <path class="solid" d="M32 33Q54 35 55 16Q36 16 32 33ZM43 43Q51 55 65 49Q59 38 43 43Z"/>
        {@render star(57,-10,1.2)}{@render star(49,6,.6)}
      </g>
    {/each}
    <path class="light" d="M-7-2L0-7L7-2L0 9Z"/>
    {@render star(0,-57)}
  {:else if picture === 'Rabbit'}
    <!-- A cottontail at the edge of a clover patch. -->
    <path class="solid" d="M9-19C-9-34-13-62-5-66C2-71 15-52 19-29C18-44 23-70 31-68C40-66 37-40 29-26Q42-23 49-9Q57 1 42 6L31 8Q35 24 24 33L30 46Q42 46 42 53H19L12 39L8 45Q18 46 17 53H-22C-54 53-54 14-31 2Q-20-5-6-4Q1-5 9-19Z"/>
    <path class="light" d="M12-27Q-4-47-4-61Q7-50 12-27ZM25-29Q23-51 31-62Q33-45 25-29ZM14 1Q21 10 31 7Q35 21 23 33Q23 17 14 1Z"/>
    <circle class="light" cx="33" cy="-12" r="4.7"/>
    <circle class="solid" cx="34" cy="-11" r="2.3"/>
    <path d="M-30 11C-6-4 12 26-9 40Q-2 40 5 45M-32 17L-26 14M11 37L10 24M43-6L49-5M43 0L49 1" stroke="#faf4df" stroke-width="3"/>
    <path class="solid" d="M-45 21C-59 9-70 25-61 33Q-60 41-47 38Q-49 29-45 21Z"/>
    <path d="M-44 54H39M-31 61H17M42 39Q46 28 55 24M-54 47L-59 43"/>
    <g class="solid" transform="translate(54 25) rotate(24)">
      {#each [-90,0,90] as a}
        <path transform="rotate({a})" d="M0 0C-13-9-5-15 0-10C5-15 13-9 0 0Z"/>
      {/each}
    </g>
    {@render star(-36,-33,1.2)}{@render star(-54,-10,.68)}{@render star(50,-36,.7)}
  {:else if picture === 'Mountains'}
    <g transform="translate(17 -20)">
      <path class="solid" d="M-24-1A24 24 0 1 1 22 10L12 3L4 10Z"/>
      {#each Array(11) as _, i}
        <path transform="rotate({i*18-90})" d="M0-30V-{i%2 ? 36 : 42}" stroke-width="2.5"/>
      {/each}
    </g>
    <path d="M-68 20L-17-34L20 9L32-5L69 25M-57 19L-19-15L-17-7L-8-14L15 13M-43 25L-25 7M-29 24L-5 2M-10 23L2 13"/>
    <path class="solid" d="M-39-9L-17-34L6-7L-9-14L-16-5L-20-13ZM25 14L33 3L61 28H38Z"/>
    {#each [-56,-39,52,65] as x}
      <path class="solid" transform="translate({x} 34) scale({x%2 ? .83 : 1.2})" d="M0-36L-8-21H-5L-11-11H-7L-14-2H-2V3H2V-2H14L7-11H11L5-21H8Z"/>
    {/each}
    {@render bird(-47,-28,.86)}{@render bird(-36,-43,.54)}
    {@render sea(36)}
  {:else if picture === 'Planet'}
    <g transform="rotate(-25)">
      <circle r="42" stroke-width="4"/>
      <path class="solid" d="M-41-7Q-19-8-5-26Q4-39 17-38Q39-27 41-6L28 18L-23 20L-41 5ZM-31 25L32 23Q4 60-31 25Z"/>
      <path d="M-32-2Q-6-7 1-21M-12-2Q7-11 18-30M-19 29Q10 33 24 26" stroke="#faf4df" stroke-width="3"/>
      <path d="M-49-10C-151 23 151 23 49-10" stroke="#faf4df" stroke-width="11"/>
      <path d="M-45-11C-156 24 156 24 45-11" stroke-width="5"/>
      <path d="M-69 12Q0 28 69 12" stroke-width="2"/>
    </g>
    {@render star(-45,-36,1.35)}{@render star(-58,-17,.65)}{@render star(8,-58,.8)}
    {@render star(49,31,1.3)}{@render star(29,51,.65)}
    <circle class="solid" cx="-22" cy="54" r="5"/>
  {:else if picture === 'Sailboat'}
    <path class="solid" d="M-55 22H58L42 37H-38ZM5-41Q29-21 46 14H5ZM-5-38Q-28-14-50 14H-42Q-27-7-5-25Z"/>
    <path d="M0-53V21M-6-38V14H-49Q-24-6-6-38M4-53L24-47L4-41Z"/>
    <path d="M-39 28H33M12-24Q24-8 30 6" stroke="#faf4df"/>
    <path d="M-70 13H-57M57 13H72M-73 20H-63M63 20H69" stroke-width="2"/>
    {@render bird(-43,-28,1.1)}{@render bird(-28,-42,.7)}
    {@render star(44,-21,1.05)}{@render star(32,-35,.56)}
    {@render sea(39)}
  {:else if picture === 'Poppy'}
    <path d="M-1 7Q11 32-2 65M4 48Q-9 34-24 26M4 32L29 12" stroke-width="4"/>
    <path class="solid" d="M2 46Q-8 16-55 13Q-45 45 2 46ZM4 32Q22-7 57-6Q51 23 4 32Z"/>
    <path d="M-32 26L-12 37M19 22L41 4" stroke="#faf4df" stroke-width="2"/>
    <g transform="translate(-5 -21) rotate(-14)">
      {#each Array(5) as _, i}
        <g transform="rotate({i*72})">
          <path class="solid" d="M0-5Q-34-38-9-42Q0-39 9-42Q34-38 0-5Z"/>
          <path d="M0-13V-29M-5-16L-9-26M5-16L10-31" stroke="#faf4df" stroke-width="1.8"/>
        </g>
      {/each}
      <circle r="10" class="light"/><circle r="6" class="solid"/>
    </g>
    {@render star(48,-30,.9)}{@render star(-56,-12,.68)}{@render star(29,44,.92)}
  {:else if picture === 'Fox'}
    <!-- The nose rests on the white tip of a curled brush. -->
    <path class="solid" d="M-50 24C-76-19-32-56 10-26Q42-22 51 9L35 26L-14 39Z"/>
    <path class="solid" d="M-19-5Q-11-20-13-51Q3-49 12-36Q23-38 32-34Q40-44 54-42Q54-23 49-14L56 3L47 2L50 8L20 21L-20 1L-11 0Z"/>
    <path class="light" d="M-8-44L5-34L-6-27ZM47-36L43-21L36-30ZM-10-6Q8-12 17 9Q30-9 46-3L18 20Z"/>
    <path d="M-13-25Q-13-9-24 0L-16 0M-5-14Q-1-8 7-12M29-11Q35-5 40-11" stroke="#faf4df" stroke-width="3.2"/>
    <path class="solid" d="M12 10Q18 7 23 11L17 17Z"/>
    <path d="M-56-6C-63 53 30 80 59 11Q43 21 20 19Q-22 15-37 0" fill="currentColor" stroke-width="4"/>
    <path d="M-53-12Q-46 14-9 18T56 11M-40 14Q-28 24-14 25M-24 32L-8 35" stroke="#faf4df"/>
    <path class="light" d="M9 21Q30 26 54 16Q42 41 10 48L18 38L7 39L16 30Z"/>
    {@render star(-36,-45,1.1)}{@render star(20,-56,.88)}
    <path d="M-32 51H32M-19 58H12"/>
  {:else if picture === 'Moon cat'}
    <!-- A stargazer with a curling tail, seen from behind. -->
    <path class="solid" d="M-15-61A59 59 0 1 0 59 11C14 47-43-3-15-61Z"/>
    <path class="solid" d="M-4 35Q-12 20 5-6Q-3-10-2-24L-4-37L8-30Q16-33 24-30L35-38L32-23Q35-12 24-6C24 7 41 22 28 37Z"/>
    <path d="M4 26C-8 39-26 20-36 32S-15 60-10 43" stroke="#faf4df" stroke-width="12"/>
    <path d="M4 26C-8 39-26 20-36 32S-15 60-10 43" stroke-width="6.5"/>
    <path d="M6-6Q12-1 23-6M1 18Q0 11 5 5M-47-9Q-51 11-40 22" stroke="#faf4df" stroke-width="3"/>
    <path d="M-6-18L-14-21M-5-14L-14-12M35-19L43-22M35-14L43-13" stroke-width="2"/>
    {@render star(12,-52,1.28)}{@render star(51,-3,.88)}{@render star(-6,-45,.54)}
    <circle class="solid" cx="28" cy="-45" r="2.4"/>
    <circle class="solid" cx="-12" cy="2" r="2.4"/>
  {:else if picture === 'Whale'}
    <path class="solid" d="M-63 0C-65-31-8-34 14-8C30 9 45 2 47-16Q28-15 21-38Q39-40 49-25Q53-41 69-41Q69-23 54-16C57 43-55 55-63 0Z"/>
    <path d="M-62 0Q-34 14-5 5M-55 10Q-36 21-12 14M-46 20Q-28 27-14 22" stroke="#faf4df" stroke-width="3.2"/>
    <path d="M-1 5Q5 24 28 17Q20 4 10 2" stroke="#faf4df" stroke-width="3.2" fill="currentColor"/>
    <circle class="light" cx="-18" cy="-4" r="4.6"/>
    <circle class="solid" cx="-17" cy="-5" r="2.2"/>
    <path d="M-24-30Q-21-55-40-44M-20-32Q-9-58 3-48M-27-55L-28-59" stroke-width="4"/>
    <circle class="solid" cx="-44" cy="-39" r="2.5"/>
    {@render star(6,-32,.8)}{@render star(-57,-25,.68)}
    {#each [0,1,2] as i}
      <path transform="translate(0 {37+i*10}) scale({1-i*.25} 1)" d="M-56 0q7-7 14 0t14 0t14 0t14 0t14 0t14 0t14 0t14 0"/>
    {/each}
  {:else if picture === 'Butterfly'}
    <ellipse class="solid" cy="7" rx="5" ry="33"/>
    <circle class="solid" cy="-21" r="6"/>
    {#each [-1,1] as side}
      <g transform="scale({side} 1)">
        <path d="M1-23Q3-42 18-48"/>
        <circle class="solid" cx="19" cy="-49" r="3.6"/>
        <path class="solid" d="M5-7Q22-42 54-45Q69-44 62-18Q59-3 48 4Q66 13 51 29Q53 42 34 45L27 58L22 46Q4 42 5 13Z"/>
        <path class="light" d="M10 0Q21-25 44-35Q38-16 10 0ZM14 4Q33-9 45-13Q43-2 35 2ZM10 11Q28 5 42 10Q39 15 26 15ZM10 16Q24 18 19 32Z"/>
        <path d="M29 1L37-10M23-9L32-31" stroke-width="2.2"/>
        <circle class="light" cx="33" cy="28" r="9"/>
        <circle class="solid" cx="33" cy="28" r="5"/>
        <circle class="light" cx="53" cy="-33" r="3.5"/>
        <circle class="light" cx="51" cy="-22" r="2.5"/>
        <circle class="light" cx="49" cy="15" r="2.7"/>
        {@render star(10,50,.69)}
      </g>
    {/each}
  {:else if picture === 'Hot air balloon'}
    <path d="M-15 31C-19 15-44 7-44-23C-44-74 44-74 44-23C44 7 19 15 15 31ZM-15 32L-9 46M15 32L9 46M0 32V46" stroke-width="3.6"/>
    <path class="solid" d="M-13 44H13L10 59H-10ZM-15 30H15V35H-15ZM0-60C-20-60-2 19-3 30H3C2 19 20-60 0-60Z"/>
    {#each [-1,1] as side}
      <g transform="scale({side} 1)">
        <path class="solid" d="M3-60C48-60 49-10 25 10L13 29H7C15 7 37-45 3-60Z"/>
        <path d="M35 29H63Q65 21 57 21Q54 8 43 17Q34 16 35 29ZM42 36H55" stroke-width="2.7"/>
        {@render star(57,-16,1.02)}
      </g>
    {/each}
    <path d="M-44-20Q-32-2-22-19Q-11-1 0-19Q11-1 22-19Q34-2 44-20" stroke="#faf4df" stroke-width="6"/>
    <path d="M-44-20Q-32-2-22-19Q-11-1 0-19Q11-1 22-19Q34-2 44-20" stroke-width="2.3"/>
    {@render bird(49,-38,.66)}{@render bird(-49,-41,.67)}
  {:else if picture === 'Compass'}
    <circle r="53" stroke-width="3.5"/>
    <circle r="46" stroke-dasharray="2.8 5.23" stroke-width="5"/>
    {#each [0,90,180,270] as angle}
      <g transform="rotate({angle})">
        <path class="solid" d="M4-15L40-40L15-4Z"/>
        <path d="M0-71L13-11L0 0L-13-11Z" fill="#faf4df"/>
        <path class="solid" d="M0-71L13-11L0 0Z"/>
      </g>
    {/each}
    <circle r="12" fill="#faf4df"/>
    <circle class="solid" r="6.5"/>
    {#each [-1,1] as side}
      {@render star(side*28,-54,.7)}{@render star(side*28,54,.7)}
    {/each}
  {:else if picture === 'Castle'}
    <!-- A pennant, two turrets and a path through the gate. -->
    <path d="M0-39V-66M-16 2V-21H16V2M-60 39Q-43 29-9 29M9 29Q43 29 60 39M-48 45H-25M25 45H48M-39 52H-22M22 52H39"/>
    <path class="solid" d="M0-66Q9-70 26-61L12-57L0-58ZM-22-20L0-48L22-20ZM-5-3V-12A5 5 0 0 1 5-12V-3Z"/>
    {#each [-1,1] as side}
      <g transform="scale({side} 1)">
        <path d="M10 1H22M24-3V30M44-3V34M59 25H50"/>
        <path class="solid" d="M16-3L34-32L52-3ZM30 17V7A4 4 0 0 1 38 7V17ZM24 22H32V30H24ZM37 27H45V34H37Z"/>
        <path d="M34-30V-40M27 0H41M30-15L34-21" stroke-width="2.6"/>
        <path d="M27-10L33-20" stroke="#faf4df" stroke-width="2"/>
        {@render star(56,-20,.91)}
        {@render bird(37,-49,.62)}
      </g>
    {/each}
    <path d="M-24 29V4H-16V10H-9V4H-3V10H3V4H9V10H16V4H24V29ZM-7 29V22A7 7 0 0 1 7 22V29Z" fill="currentColor" fill-rule="evenodd"/>
    <path d="M-6 31C-6 43 15 44-11 62M6 31C6 41 29 46 7 62" stroke-width="3.2"/>
  {/if}
</g>

<style>
  .solid { fill:currentColor; stroke:none; }
  .light { fill:#faf4df; stroke:none; }
</style>
