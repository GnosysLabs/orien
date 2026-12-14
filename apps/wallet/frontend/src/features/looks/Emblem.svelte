<script lang="ts">
  // A star sign emblem: the sign drawn in a thin hexagon, coloured by its element.
  import type { Item } from './looks.ts';
  let { item, size = 22 }: { item: Item; size?: number } = $props();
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
  };
</script>

<svg class="emblem" viewBox="0 0 24 24" width={size} height={size} role="img" aria-label={item.label}
  style:color={item.tone} style:filter="drop-shadow(0 0 {Math.max(2, size / 5)}px {item.tone}66)">
  <title>{item.label}</title>
  <path d="M12 1.6 21.2 6.9v10.2L12 22.4l-9.2-5.3V6.9z" fill="currentColor" fill-opacity=".09" stroke="currentColor" stroke-opacity=".5" stroke-width="1"/>
  <path d="M12 1.6v1.6M12 20.8v1.6" stroke="currentColor" stroke-opacity=".5" stroke-width="1"/>
  <path d={glyphs[item.sign ?? '']} fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
</svg>

<style>
  .emblem { flex: none; display: inline-block; vertical-align: middle; }
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) .emblem {
    filter: brightness(.62) saturate(1.5) !important;
  }
</style>
