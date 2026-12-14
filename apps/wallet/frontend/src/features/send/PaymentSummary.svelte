<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import type { Unit } from '../../services/wallet.ts';

  let { unit, amount, fee, total, after, deposit }: {
    unit: Unit; amount: string; fee: string; total: string; after?: string | null; deposit?: string | null;
  } = $props();
  const { t } = display();
</script>

<dl>
  <div><dt>{t('Amount')}</dt><dd>{amount} {unit}</dd></div>
  <div><dt>{t('Network fee')}</dt><dd>{fee} {unit === 'ORN' ? 'ORN' : 'SOL'}</dd></div>
  {#if deposit}<div><dt>USDC account deposit</dt><dd>{deposit} SOL</dd></div>{/if}
  {#if unit !== 'USDC'}<div class="total"><dt>{t('Total')}</dt><dd>{total} {unit}</dd></div>{/if}
  {#if after}<div><dt>{t('Balance after')}</dt><dd>{after} {unit}</dd></div>{/if}
</dl>

<style>
  dl { margin-top: 15px; border-top: 1px solid var(--stroke); padding-top: 9px; margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  div { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 32px; }
  dt { flex: none; }
  dd { user-select: text; -webkit-user-select: text; color: var(--ink); font-weight: 490; text-align: right; }
  .total { color: var(--ink); font-weight: 550; }
</style>
