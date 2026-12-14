<script lang="ts">
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import { display } from '../../preferences.svelte.ts';
  import { errorText, isFinished, type Order } from '../../services/exchange.ts';
  import { approx, exchangeFailure, orderTitle, stageLine } from './copy.ts';
  import type { ExchangeSession } from './session.svelte.ts';

  export type Tab = 'history' | 'buys' | 'sells';
  // Your orders: what is under way, and what finished, as flat rows.
  let { session, tab = $bindable(), open }: { session: ExchangeSession; tab: Tab; open: (id: string) => void } = $props();
  const d = display();
  const { t, settings } = d;
  let confirming = $state<string>();
  let problem = $state('');
  let busy = $state(false);

  const newest = (a: Order, b: Order) => b.created - a.created;
  const buys = $derived(session.orders.filter(o => o.role === 'buy' && !isFinished(o)).sort(newest));
  const sells = $derived(session.orders.filter(o => o.role === 'sell' && !isFinished(o)).sort(newest));
  const finished = $derived(session.orders.filter(isFinished).sort(newest));
  const tabs = $derived([
    { id: 'history' as Tab, label: t('History'), count: 0 },
    { id: 'buys' as Tab, label: t('Open buys'), count: buys.length },
    { id: 'sells' as Tab, label: t('Open sells'), count: sells.length },
  ]);
  const list = $derived(tab === 'history' ? finished : tab === 'buys' ? buys : sells);

  async function cancel(order: Order) {
    if (confirming !== order.id) { confirming = order.id; return; }
    busy = true; problem = '';
    try { await session.service.cancel(order.id); confirming = undefined; void session.refresh(); }
    catch (error) { problem = exchangeFailure(errorText(error), t).text; }
    finally { busy = false; }
  }
</script>

<section aria-label={t('Your orders')}>
  <div class="kinds" role="group">
    {#each tabs as item (item.id)}
      <button type="button" aria-pressed={tab === item.id} onclick={() => tab = item.id}>{item.label}{#if item.count}<sup>{item.count}</sup>{/if}</button>
    {/each}
  </div>
  {#if session.recovered}
    <p class="note" role="status">
      <span>{d.format('Found {0} SOL left from an old buy order and sent it back to {1}.', session.recovered.sol, session.recovered.to)}</span>
      <button type="button" aria-label={t('Close')} onclick={() => session.dismissRecovered()}>×</button>
    </p>
  {/if}
  {#if !session.mine}
    <p class="none">{session.problem || ''}</p>
  {:else if !session.mine.signedIn}
    <p class="none">{t('Sign in to Orien Network under Community to use the exchange.')}</p>
  {:else if !list.length}
    <p class="none">{tab === 'history' ? t('No finished swaps yet') : tab === 'buys' ? t('No open buy orders') : t('No open sell orders')}</p>
  {:else}
    <div class="line head" aria-hidden="true"><span>{t('Order')}</span><span>{t('Status')}</span><span>{t('Total')}</span><span></span><span></span></div>
    {#each list as order (order.id)}
      <div class="line" role="presentation" onclick={() => open(order.id)}>
        <button class="title" onclick={e => { e.stopPropagation(); open(order.id); }}>{orderTitle(order, d)}</button>
        <span>{stageLine(order, d)}</span>
        <span class="r">{approx(order.sol, session.money, session.rates, settings.language)}</span>
        {#if order.canCancel}
          <button class="action" disabled={busy} onclick={e => { e.stopPropagation(); void cancel(order); }} onblur={() => confirming = undefined}>
            {confirming === order.id ? t('Tap again to cancel') : t('Cancel')}</button>
        {:else}<span></span>{/if}
        <ChevronRight size={14}/>
      </div>
    {/each}
  {/if}
  {#if problem}<p class="note" role="alert">{problem}</p>{/if}
</section>

<style>
  section { flex: 1; min-height: 0; overflow-y: auto; font-size: 13px; font-variant-numeric: tabular-nums; }
  .kinds { display: flex; align-items: center; gap: 18px; min-height: 44px; padding: 0 var(--gx); border-bottom: 1px solid var(--divider); font-size: 12.5px; color: var(--dim); }
  .kinds button { font-weight: 490; }
  .kinds button:hover, .kinds button[aria-pressed=true] { color: var(--ink); font-weight: 560; }
  sup { margin-left: 5px; font-size: 11px; color: var(--dim); vertical-align: baseline; }
  .line { display: grid; grid-template-columns: minmax(0, 2fr) minmax(0, 2fr) minmax(70px, .8fr) auto 16px; align-items: center; gap: 14px; min-height: 46px; padding: 6px var(--gx); border-bottom: 1px solid var(--divider); color: var(--dim); cursor: pointer; }
  .line.head { min-height: 33px; padding-block: 0; font-size: 11.5px; cursor: default; }
  .line:not(.head):hover { background: var(--surface); }
  .title { text-align: left; color: var(--ink); font-weight: 520; }
  .r { text-align: right; }
  .line :global(svg) { color: var(--dim); }
  .action { min-height: 28px; }
  .none { margin: 0; padding: 48px var(--gx); text-align: center; color: var(--dim); font-size: 12.5px; }
  .note { display: flex; justify-content: space-between; gap: 10px; margin: 0; padding: 10px var(--gx); color: var(--quiet); font-size: 12.5px; border-bottom: 1px solid var(--divider); }
  .note button { color: var(--dim); }
  @container (max-width: 760px) {
    .line { grid-template-columns: minmax(0, 1fr) auto 16px; row-gap: 2px; }
    .line.head { display: none; }
    .line > :nth-child(2) { grid-row: 2; grid-column: 1; font-size: 12px; }
    .line > :nth-child(3) { display: none; }
    .line > :nth-child(4) { grid-row: 1 / span 2; grid-column: 2; }
    .line > :nth-child(5) { grid-row: 1 / span 2; grid-column: 3; }
  }
</style>
