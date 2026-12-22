<script lang="ts">
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import { display } from '../../preferences.svelte.ts';
  import { errorText, isFinished, type Order } from '../../services/exchange.ts';
  import { approx, exchangeFailure, offerTitle, orderTitle, stageLine } from './copy.ts';
  import { engineText } from './engine.ts';
  import { cancelButton, cancelStatus, idle, tapCancel } from './cancelling.ts';
  import type { ExchangeSession } from './session.svelte.ts';
  import { cardOf, sellCard } from './share.ts';
  import ShareOffer from './ShareOffer.svelte';

  export type Tab = 'open' | 'history' | 'trades' | 'balances';
  // The panel under the chart: what is under way, what finished, the swaps that
  // completed, and what this wallet holds, as flat rows.
  let { session, tab = $bindable(), open, orn, sol }: { session: ExchangeSession; tab: Tab; open: (id: string) => void; orn: string | null; sol: string | null } = $props();
  const d = display();
  const { t, settings } = d;
  let problem = $state('');
  let busy = $state(false);

  const newest = (a: Order, b: Order) => b.created - a.created;
  const under = $derived(session.orders.filter(o => !isFinished(o)).sort(newest));
  const finished = $derived(session.orders.filter(isFinished).sort(newest));
  const completed = $derived(finished.filter(o => o.stage === 'done'));
  // An open offer that already has its own order row is not listed twice.
  const offers = $derived(tab === 'open' ? session.myOffers.filter(o => !session.orders.some(r => r.offer === o.id)) : []);
  const tabs = $derived([
    { id: 'open' as Tab, label: t('Open orders'), count: under.length + offers.length },
    { id: 'history' as Tab, label: t('Order history'), count: finished.length },
    { id: 'trades' as Tab, label: t('My trades'), count: completed.length },
    { id: 'balances' as Tab, label: t('Wallet balances'), count: 0 },
  ]);
  const list = $derived(tab === 'open' ? under : tab === 'history' ? finished : completed);
  let withdrawing = $state<number>();
  /** Cancelled here: said at once, before the list catches up. */
  let cancelling = $state(idle());
  let asking = $state(false);
  let password = $state('');
  const holdings = $derived([['ORN', orn], ['SOL', sol]].filter((x): x is [string, string] => x[1] !== null));

  async function withdraw(id: number) {
    if (withdrawing !== id) { withdrawing = id; return; }
    busy = true; problem = '';
    try {
      await session.service.cancelOffer(id, asking ? password : null);
      withdrawing = undefined; password = ''; asking = false; void session.refresh();
    } catch (error) {
      const failure = exchangeFailure(errorText(error), d);
      if (failure.ask) asking = true;
      problem = failure.text;
    } finally { busy = false; }
  }
  async function cancel(order: Order) {
    problem = '';
    const failed = await tapCancel(cancelling, order.id, () => session.service.cancel(order.id), next => cancelling = next);
    if (failed !== null) problem = exchangeFailure(errorText(failed), d).text;
    else if (cancelling.done.includes(order.id)) void session.refresh();
  }
</script>

<section aria-label={t('Your orders')}>
  <nav class="kinds" data-sticky-header>
    {#each tabs as item (item.id)}
      <button type="button" aria-pressed={tab === item.id} onclick={() => tab = item.id}>{item.label}{#if item.count}<sup>{item.count}</sup>{/if}</button>
    {/each}
  </nav>
  {#if session.recovered}
    <p class="note" role="status">
      <span>{d.format('Found {0} SOL left from an old buy order and sent it back to {1}.', session.recovered.sol, session.recovered.to)}</span>
      <button type="button" aria-label={t('Close')} onclick={() => session.dismissRecovered()}>×</button>
    </p>
  {/if}
  {#if tab === 'balances'}
    <div class="line bal head" aria-hidden="true"><span>{t('Asset')}</span><span class="r">{t('Balance')}</span></div>
    {#each holdings as [unit, amount] (unit)}
      <div class="line bal"><span class="title">{unit}</span><span class="r">{amount}</span></div>
    {:else}<p class="none">—</p>{/each}
  {:else if !session.mine}
    <p class="none">{engineText(session.problem, d)}</p>
  {:else if !session.mine.signedIn}
    <p class="none">{t('Sign in to Orien Network under Community to use the exchange.')}</p>
  {:else if !list.length && !offers.length}
    <p class="none">{tab === 'open' ? t('No open orders') : tab === 'history' ? t('No finished swaps yet') : t('No trades yet')}</p>
  {:else}
    <div class="line head" aria-hidden="true"><span>{t('Order')}</span><span>{t('Status')}</span><span class="r">{t('Total')}</span><span></span><span></span></div>
    {#each offers as offer (offer.id)}
      <div class="line mine">
        <span class="title">{offerTitle(offer, d)}</span>
        <span>{offer.offline ? t('Seller offline') : t('On the order book · waiting for a buyer')}</span>
        <span class="r">{approx(offer.sol, session.money, session.rates, settings.language)}</span>
        <span class="acts">
          <ShareOffer offer={sellCard(offer)} solana={session.rates}/>
          <button class="action" disabled={busy} onclick={() => void withdraw(Number(offer.id))} onblur={() => { if (!asking) withdrawing = undefined; }}>
            {withdrawing === offer.id ? t('Tap again to withdraw') : t('Withdraw')}</button>
        </span>
        <span></span>
      </div>
    {/each}
    {#each list as order (order.id)}
      {@const said = cancelStatus(cancelling, order.id, order.stage)}
      {@const button = order.canCancel ? cancelButton(cancelling, order.id, 'Cancel') : null}
      {@const card = said ? undefined : cardOf(order, session.offers, session.book?.offers ?? [])}
      <div class="line" role="presentation" onclick={() => open(order.id)}>
        <button class="title" onclick={e => { e.stopPropagation(); open(order.id); }}>{orderTitle(order, d)}</button>
        <span>{said ? t(said) : stageLine(order, d, true)}</span>
        <span class="r">{approx(order.sol, session.money, session.rates, settings.language)}</span>
        <span class="acts" role="presentation" onclick={e => e.stopPropagation()}>
          {#if card}<ShareOffer offer={card} solana={session.rates}/>{/if}
          {#if button}
            <button class="action" disabled={busy || button.disabled} aria-busy={cancelling.working === order.id} onclick={() => void cancel(order)} onblur={() => { if (cancelling.working === undefined) cancelling = { ...cancelling, confirming: undefined }; }}>
              {t(button.label)}</button>
          {/if}
        </span>
        <ChevronRight size={14}/>
      </div>
    {/each}
  {/if}
  {#if asking}
    <label class="field"><span>{t('Wallet password')}</span>
      <input type="password" bind:value={password} autocomplete="current-password" disabled={busy}
        onkeydown={e => { if (e.key === 'Enter' && withdrawing !== undefined) void withdraw(withdrawing); }}/></label>
  {/if}
  {#if problem}<p class="note" role="alert">{problem}</p>{/if}
</section>

<style>
  section { display: flex; flex-direction: column; height: 100%; min-height: 0; overflow-y: auto; font-size: 13px; font-variant-numeric: tabular-nums; }
  .kinds { display: flex; align-items: center; gap: 25px; flex: none; padding: 0 var(--gx); border-bottom: 1px solid var(--stroke); color: var(--dim); }
  .kinds button { position: relative; min-height: 42px; font-weight: 490; }
  .kinds button:hover, .kinds button[aria-pressed=true] { color: var(--ink); }
  .kinds button[aria-pressed=true]::after { content: ''; position: absolute; left: 0; right: 0; bottom: -1px; height: 2px; background: var(--accent); }
  sup { margin-left: 6px; font-size: 11px; color: var(--dim); vertical-align: baseline; }
  .line { display: grid; flex: none; grid-template-columns: minmax(0, 2fr) minmax(0, 2fr) minmax(70px, .8fr) auto 16px; align-items: center; gap: 14px; min-height: 46px; padding: 10px var(--gx); line-height: 1.35; border-bottom: 1px solid var(--divider); color: var(--dim); cursor: pointer; }
  .line.bal { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); cursor: default; }
  .line.head { min-height: 33px; padding-block: 0; font-size: 11.5px; cursor: default; }
  .line:not(.head):not(.bal):hover { background: var(--surface); }
  .title { text-align: left; color: var(--ink); font-weight: 520; }
  .r { text-align: right; }
  .line :global(svg) { color: var(--dim); }
  .acts { display: flex; align-items: center; justify-content: flex-end; gap: 8px; cursor: default; }
  .acts :global(.action) { min-height: 28px; }
  .line.mine { cursor: default; }
  .field { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 42px; padding: 0 var(--gx); border-bottom: 1px solid var(--divider); color: var(--dim); }
  .field input { flex: 1; min-width: 0; text-align: right; outline: none; color: var(--ink); }
  .none { margin: 0; padding: 32px var(--gx); text-align: center; color: var(--dim); font-size: 12.5px; }
  .note { display: flex; justify-content: space-between; gap: 10px; margin: 0; padding: 10px var(--gx); color: var(--quiet); font-size: 12.5px; border-bottom: 1px solid var(--divider); }
  .note button { color: var(--dim); }
  @container (max-width: 760px) {
    .line:not(.bal) { grid-template-columns: minmax(0, 1fr) auto 16px; row-gap: 2px; }
    .line.head { display: none; }
    .line:not(.bal) > :nth-child(2) { grid-row: 2; grid-column: 1; font-size: 12px; }
    .line:not(.bal) > :nth-child(3) { display: none; }
    .line:not(.bal) > :nth-child(4) { grid-row: 1 / span 2; grid-column: 2; }
    .line:not(.bal) > :nth-child(5) { grid-row: 1 / span 2; grid-column: 3; }
  }
</style>
