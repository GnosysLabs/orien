<script lang="ts">
  import Eye from '@lucide/svelte/icons/eye';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import Layers from '@lucide/svelte/icons/layers';
  import type { Overview } from '../../services/wallet.ts';
  import { formatAmount } from '../../services/amount.ts';
  import { display } from '../../preferences.svelte.ts';

  let { overview }: { overview: Overview } = $props();
  const view = display();
  const { t } = view;
  const hidden = $derived(view.settings.hidden);
  const balance = $derived(hidden || overview.balance === null ? '—' : formatAmount(overview.balance, view.expanded));
  const toggle = $derived(t(hidden ? 'Show balance' : 'Hide balance'));
  const precision = $derived(t(view.expanded ? 'Tap for the shorter balance' : 'Tap to see every decimal'));
</script>

<section class="balance" aria-label={t('Balance')}>
  <div class="heading">
    <h2>{t('Balance')}</h2>
    <button aria-label={toggle} title={toggle} onclick={() => view.settings.hidden = !hidden}>
      {#if hidden}<EyeOff size={19} />{:else}<Eye size={19} />{/if}
    </button>
  </div>
  <button class="amount" disabled={hidden || overview.balance === null}
    title={hidden || overview.balance === null ? undefined : precision}
    aria-pressed={view.expanded} onclick={() => view.expanded = !view.expanded}>
    <span class:long={balance.length > 11} class:longest={balance.length > 16}>
      {hidden ? '••••••' : balance}
    </span>
    <small>ORN</small>
  </button>
  {#if !hidden && overview.staked}
    <div class="stake">
      <Layers size={16} />
      <span><strong>{formatAmount(overview.staked, view.expanded)}</strong> {t('ORN staked')}</span>
    </div>
  {/if}
</section>

<style>
  .balance {
    position: relative;
    isolation: isolate;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    padding: 19px 24px 24px;
    min-height: 202px;
    background: var(--pearl);
    background-size: 180% 100%;
    border-radius: 22px;
    color: var(--pearl-ink);
    box-shadow: inset 0 1px 0 #ffffffb0, 0 5px 18px #0001;
  }
  .balance::before {
    content: '';
    position: absolute;
    z-index: -1;
    right: -66px;
    bottom: -88px;
    width: 285px;
    height: 285px;
    opacity: 0.11;
    background: currentColor;
    -webkit-mask: url('../../../../ui/mark.svg') center / contain no-repeat;
    mask: url('../../../../ui/mark.svg') center / contain no-repeat;
  }
  @media (prefers-reduced-motion: no-preference) {
    .balance { animation: drift 24s ease-in-out alternate infinite; }
    @keyframes drift { to { background-position: 100% 50%; } }
  }
  .heading, .amount, .stake { display: flex; align-items: center; }
  .heading { justify-content: space-between; }
  h2 { margin: 0; font-size: 15px; font-weight: 550; }
  .heading button { border-radius: 50%; width: 44px; height: 44px; display: grid; place-items: center; margin: -8px -11px -8px 0; }
  .heading button:hover { background: #0001; }
  .amount {
    align-self: start; max-width: 100%; flex-wrap: wrap; align-items: baseline;
    column-gap: 10px; margin: 12px 0 22px; min-height: 48px; text-align: left;
    line-height: 1.1; letter-spacing: -0.05em; font-size: clamp(36px, 4vw, 48px);
    font-variant-numeric: tabular-nums; font-weight: 630; overflow-wrap: anywhere;
  }
  .amount .long { font-size: 0.68em; }
  .amount .longest { font-size: 0.53em; }
  .amount small { font-size: 16px; letter-spacing: 0.03em; font-weight: 600; }
  .stake { margin-top: auto; font-size: 13px; gap: 8px; overflow-wrap: anywhere; }
  .stake strong { font-weight: 650; }
  @media (max-width: 740px) {
    .balance { min-height: 173px; padding: 15px 20px 19px; }
    .amount { margin: 8px 0 18px; }
  }
</style>
