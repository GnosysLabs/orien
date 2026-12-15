<script lang="ts">
  let { size = 16 }: { size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor"
  stroke-width="2" stroke-linecap="round" aria-hidden="true">
  <circle cx="12" cy="12" r="7.5"/>
  <path transform="rotate(-30 12 12)" d="M5 9.4C2.3 10 .5 10.9 .5 12c0 4.4 23 4.4 23 0 0-1.1-1.8-2-4.5-2.6"/>
</svg>
