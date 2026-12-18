<script lang="ts">
  import type { PortfolioClient } from '../../services/portfolio.ts';
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { formatAmount } from '../../services/amount.ts';
  import type { Asset, Unit } from '../../services/wallet.ts';
  import { assets } from './panels.ts';
  import SolanaSwapAction from './SolanaSwapAction.svelte';

  let { choices, active, change, usdt, client, owner, address, swap }: {
    swap?: () => void;
    client?: PortfolioClient; owner: string; address?: string | null;
    usdt?: () => void; choices: readonly Asset[]; active: Unit; change: (unit: Unit) => void;
  } = $props();
  const { settings, t } = display();
  let usdtBalance = $state<string | null>(null);
  $effect(() => {
    usdtBalance = null;
    if (!usdt || !client || !address || settings.hidden) return;
    let current = true;
    void client.request<string>(owner, { kind: 'solana_usdt' }).then(value => {
      if (current) usdtBalance = value;
    }).catch(() => {});
    return () => { current = false; };
  });
</script>

<div role="group" aria-label={'Solana · ' + t('Currency')}>
  {#each choices as { unit, balance } (unit)}
    {#if unit !== 'ORN'}
      <button aria-pressed={active === unit} title={assets[unit]} onclick={() => { if (unit !== active) change(unit); }}>
        <Mark {unit} size={19}/>{unit}
        <span>{settings.hidden ? '••••' : balance === null ? '—' : formatAmount(balance, false)}</span>
      </button>
    {/if}
  {/each}
  {#if usdt}
    <button aria-pressed="false" onclick={usdt}><Mark unit="usdt" size={19}/>USDT
      <span>{settings.hidden ? '••••' : usdtBalance === null ? '—' : formatAmount(usdtBalance, false)}</span>
    </button>
  {/if}
  {#if swap}<SolanaSwapAction {swap} usdt={!!client}/>{/if}
</div>

<style>
  div { display: flex; flex-wrap: wrap; gap: 8px; padding-top: 18px; }
  button { display: flex; gap: 7px; align-items: center; padding: 10px 13px; border: 1px solid var(--stroke);
    border-radius: 12px; font-size: 13px; font-weight: 540; min-height: 42px; }
  button:hover, button[aria-pressed="true"] { background: var(--panel); border-color: var(--quiet); }
  button[aria-pressed="true"] { border-color: var(--accent); }
  span { margin-left: auto; color: var(--dim); font-variant-numeric: tabular-nums; font-weight: 440; }
  @media (max-width: 660px) {
    div { padding-top: 12px; }
    button { flex: 1 1 120px; flex-wrap: wrap; padding: 9px; }
  }
</style>
