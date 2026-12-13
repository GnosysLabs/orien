<script lang="ts">
  import type { Unit } from '../services/wallet.ts';

  let { unit = 'ORN', size = 16 }: { unit?: Unit; size?: number } = $props();
</script>

<span data-unit={unit} aria-hidden="true" style:width={size + 'px'} style:height={size + 'px'}></span>

<style>
  span {
    display: inline-block;
    flex: none;
    background: currentColor;
    -webkit-mask: var(--glyph) center / var(--scale) no-repeat;
    mask: var(--glyph) center / var(--scale) no-repeat;
  }
  /* Orien's viewBox includes its own margin. Match the other glyphs optically. */
  [data-unit="ORN"] { --glyph: url('../../../ui/mark.svg'); --scale: 136%; }
  [data-unit="SOL"] { --glyph: url('../../../ui/chains/solana.svg'); --scale: 89%; }
  [data-unit="USDC"] { --glyph: url('../../../ui/chains/usdc-glyph.svg'); --scale: 100%; }
</style>
