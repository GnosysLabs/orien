<script lang="ts">
  let { width = '100%', height = '14px', round = false }: { width?: string; height?: string; round?: boolean } = $props();
</script>

<span class="bone" aria-hidden="true" style:width={width} style:height={height} style:border-radius={round ? '50%' : '6px'}></span>

<style>
  .bone { display: block; flex: none; background: linear-gradient(90deg, var(--selected) 0%, var(--stroke) 50%, var(--selected) 100%); background-size: 200% 100%; }
  @media (prefers-reduced-motion: no-preference) { .bone { animation: shimmer 1.3s ease-in-out infinite; } }
  @keyframes shimmer { from { background-position: 100% 0; } to { background-position: -100% 0; } }
</style>
