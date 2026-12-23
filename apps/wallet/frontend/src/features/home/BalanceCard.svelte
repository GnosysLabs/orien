<script lang="ts">
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import ArrowRightLeft from '@lucide/svelte/icons/arrow-right-left';
  import Eye from '@lucide/svelte/icons/eye';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import Layers from '@lucide/svelte/icons/layers';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import ArrowDownLeft from '@lucide/svelte/icons/arrow-down-left';
  import { briefAmount, formatAmount } from '../../services/amount.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Destination } from './panels.ts';
  import type { Snippet } from 'svelte';
  import Skeleton from '../../components/Skeleton.svelte';

  let { worth, asset, staked, inOrders, open, togglePrivacy, canSend, canReceive = true, pending, swap }: {
    /** What the balance comes to in the person's own currency. */
    worth?: Snippet;
    swap?: () => void;
    canSend: boolean; canReceive?: boolean; pending: boolean;
    asset: { unit: string; balance: string | null; loading?: boolean; notice?: string }; staked: string | null;
    /** ORN locked in the wallet's sell orders: not in the balance, still the person's. */
    inOrders?: string;
    open: (page: Destination) => void; togglePrivacy: () => void;
  } = $props();
  const view = display();
  const { t, format, settings } = view;
  // While the wallet is first read, a placeholder rather than a dash. With a
  // notice the balance couldn't be read, and only the activity still is.
  const reading = $derived(!settings.hidden && asset.balance === null && !!asset.loading && !asset.notice);
  const balance = $derived(settings.hidden ? '••••••' : asset.balance === null ? '—' :
    formatAmount(asset.balance, view.expanded));
  const toggle = $derived(t(settings.hidden ? 'Show balance' : 'Hide balance'));
  const precision = $derived(t(view.expanded ? 'Tap for the shorter balance' : 'Tap to see every decimal'));
</script>

<section aria-label={t('Balance')}>
  <div>
    <h1>{t('Available balance')}
      <button class="icon" aria-label={toggle} title={toggle} onclick={togglePrivacy}>
        {#if settings.hidden}<EyeOff size={15} />{:else}<Eye size={15} />{/if}
      </button>
    </h1>
    <button class="amount" class:long={balance.length > 13}
      disabled={settings.hidden || asset.balance === null}
      title={settings.hidden || asset.balance === null ? undefined : precision}
      aria-pressed={view.expanded} aria-busy={reading} onclick={() => view.expanded = !view.expanded}>
      {#if reading}<span class="reading"><Skeleton width="100%" height="30px"/></span>{:else}{balance.split('.')[0]}{#if balance.includes('.')}<span>.{balance.split('.')[1]}</span>{/if}{/if}<small>{asset.unit}</small>
    </button>
    {#if !settings.hidden && asset.balance !== null}{@render worth?.()}{/if}
    {#if !settings.hidden && asset.unit === 'ORN' && (staked || inOrders)}
      <div class="aside">
        {#if staked}
          <button class="stake" onclick={() => open('Staking')}>
            <Layers size={14}/>{view.expanded ? formatAmount(staked, true) : staked} {t('ORN staked')}<ChevronRight size={13}/>
          </button>
        {/if}
        {#if inOrders}
          <button class="stake" onclick={() => open('Exchange')}>
            <ArrowLeftRight size={14}/>{format('{0} ORN in sell orders', briefAmount(inOrders, view.expanded))}<ChevronRight size={13}/>
          </button>
        {/if}
      </div>
    {/if}
  </div>
  <div class="actions">
    <button disabled={!canSend} title={canSend ? t('Send') + ' ' + asset.unit : t('Not available')} class="action primary"
      onclick={() => open('Send')}><ArrowUpRight size={16}/>{t('Send')}{#if pending && !settings.hidden} · {t('Pending')}{/if}</button>
    <button class="action" disabled={!canReceive} onclick={() => open('Receive')}><ArrowDownLeft size={16}/>{t('Receive')}</button>
    {#if swap}
      <button class="action" disabled={settings.hidden} onclick={swap}><ArrowRightLeft size={16}/>{t('Swap')}</button>
    {/if}
  </div>
</section>

<style>
  section { display: flex; flex-wrap: wrap; gap: 16px; align-items: center; justify-content: space-between; padding: 33px var(--gutter, 0px) 30px; margin-inline: calc(var(--gutter, 0px) * -1); border-bottom: 1px solid var(--stroke); }
  section > div { min-width: 0; max-width: 100%; }
  h1, .stake, .actions { display: flex; align-items: center; }
  h1 { color: var(--dim); font-size: 13px; font-weight: 450; }
  h1 .icon { margin-block: -7px; }
  .amount { display: block; text-align: left; max-width: 100%; overflow-wrap: anywhere; font-size: 37px; font-weight: 500; line-height: 1.2; letter-spacing: -.038em; font-variant-numeric: tabular-nums; margin: 6px 0 10px; }
  .amount:disabled { opacity: 1; cursor: default; }
  .amount span { color: var(--quiet); }
  .amount .reading { display: inline-block; vertical-align: -3px; width: 168px; max-width: 46vw; }
  .amount.long { font-size: 28px; }
  small { font-size: 18px; letter-spacing: -.018em; color: var(--dim); font-weight: 480; margin-left: 9px; }
  .aside { display: flex; flex-wrap: wrap; gap: 4px 20px; }
  .stake { font-size: 12.5px; gap: 6px; color: var(--dim); }
  .stake:hover { color: var(--ink); }
  .actions { gap: 8px; flex-wrap: wrap; }
  .primary { background: var(--ink); color: var(--background); font-weight: 570; }
  .primary:enabled:hover { background: var(--quiet); color: var(--background); }
  .actions :disabled { opacity: .84; }
  @media (max-width: 740px) {
    section { padding-block: 22px; gap: 8px; }
    .amount { font-size: 32px; }
    .amount.long { font-size: 23px; }
    .actions { margin-top: 8px; }
  }
  /* iPhone: the balance block and equal buttons filling the row. */
  :global(.phone) section { display: block; padding: 20px var(--gutter, 16px) 22px; margin-inline: calc(var(--gutter, 0px) * -1); }
  :global(.phone) .actions { display: grid; grid-auto-flow: column; grid-auto-columns: minmax(0, 1fr); gap: 10px; margin-top: 18px; }
  :global(.phone) .actions .action { justify-content: center; min-height: 48px; border-radius: 12px; font-size: 15px; gap: 8px; }
  :global(.phone) .stake { min-height: 32px; }
</style>
