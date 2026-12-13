<script lang="ts">
  let { size = 20 }: { size?: number } = $props();
</script>

<!-- Wallet 1.x rays-emblem, with the trail tinted by the wallet theme. -->
<svg width={size} height={size} viewBox="-20 -20 40 40" aria-hidden="true">
  <path fill="var(--rays-sunlight)" d="M0-17C1.9-6.1 3.9-3.1 12 0 3.9 2.6 2 6 0 16-2 6-4 2.6-12 0-4-3.1-1.9-6.1 0-17Z"/>
  <path fill="#ffaf48" opacity=".72" d="M0 0 12 0C3.9 2.6 2 6 0 16ZM0 0-12 0C-4-3.1-1.9-6.1 0-17Z"/>
  <path fill="#fff9d7" d="M0-9Q.9-1.4 6 0 1 1.3 0 8-1 1.3-6 0-1-1.4 0-9"/>
  <path fill="var(--rays-ink)" d="M-6-5C-14-1-20 5-18 9-15 15 10 4 17-7 7 2-13 9-15 6-16 4-11-1-6-5Z"/>
  <circle cx="13.3" cy="-9.8" r="2.2" fill="var(--rays-sunlight)"/>
</svg>

<style>
  svg { flex: none; overflow: visible; display: inline-block; vertical-align: -.16em;
    --rays-sunlight: #ffe29f; --rays-ink: var(--accent); }
  :global(.orien[data-theme="minimal"]) svg { --rays-ink: #d6cdf3; }
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) svg {
    --rays-sunlight: #a45b07;
  }
</style>
