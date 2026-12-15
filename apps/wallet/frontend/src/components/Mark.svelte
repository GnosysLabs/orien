<script lang="ts">
  import type { networkTabs } from '../services/portfolio.ts';
  import type { Unit } from '../services/wallet.ts';

  let { unit = 'ORN', size = 16 }: { unit?: Unit | typeof networkTabs[number]['logo'] | 'usdt'; size?: number } = $props();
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
  [data-unit="USDC"] { --glyph: url('../assets/usdc.svg'); --scale: 100%; }
  [data-unit="bitcoin"] { --glyph: url('../../../ui/chains/web3icons/bitcoin.svg'); --scale: 116%; }
  [data-unit="ethereum"] { --glyph: url('../../../ui/chains/web3icons/ethereum.svg'); --scale: 116%; }
  [data-unit="binance-smart-chain"] { --glyph: url('../../../ui/chains/web3icons/binance-smart-chain.svg'); --scale: 116%; }
  [data-unit="base"] { --glyph: url('../../../ui/chains/web3icons/base.svg'); --scale: 116%; }
  [data-unit="arbitrum-one"] { --glyph: url('../../../ui/chains/web3icons/arbitrum-one.svg'); --scale: 116%; }
  [data-unit="polygon"] { --glyph: url('../../../ui/chains/web3icons/polygon.svg'); --scale: 116%; }
  [data-unit="avalanche"] { --glyph: url('../../../ui/chains/web3icons/avalanche.svg'); --scale: 116%; }
  [data-unit="optimism"] { --glyph: url('../../../ui/chains/web3icons/optimism.svg'); --scale: 116%; }
  [data-unit="usdt"] { --glyph: url('../../../ui/chains/web3icons/usdt.svg'); --scale: 116%; }
</style>
