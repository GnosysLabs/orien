<script lang="ts">
  import sol from '../../../ui/chains/solana.svg';
  import usdc from '../../../ui/chains/usdc.png';
  import type { Unit } from '../services/wallet.ts';

  let { unit = 'ORN', size = 16, square = false }: {
    unit?: Unit; size?: number; square?: boolean;
  } = $props();
</script>

<i class:square style:width={size + 'px'} style:height={size + 'px'} aria-hidden="true">
  {#if unit === 'ORN'}<span></span>
  {:else}<img alt="" class:sol={unit === 'SOL'} src={unit === 'SOL' ? sol : usdc} />{/if}
</i>

<style>
  i { display: grid; place-items: center; flex: none; border-radius: 50%; overflow: hidden; background: #0d0d14; box-shadow: 0 0 0 1px #9995be33; }
  .square { border-radius: 28%; }
  img { width: 100%; }
  img.sol { width: 65%; }
  span {
    width: 100%; height: 100%;
    background: linear-gradient(140deg,#f5cec8,#b5aff2 45%,#aadbd9 70%,#ecc796);
    -webkit-mask: url('../../../ui/mark.svg') center / contain no-repeat;
    mask: url('../../../ui/mark.svg') center / contain no-repeat;
  }
</style>
