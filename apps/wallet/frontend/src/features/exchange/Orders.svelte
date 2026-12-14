<script lang="ts">
  import { onMount, tick } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import { errorText, isFinished, type Order } from '../../services/exchange.ts';
  import { approx, exchangeFailure, orderTitle, stageLine } from './copy.ts';
  import type { ExchangeSession } from './session.svelte.ts';
  import Trades from './Trades.svelte';

  export type Tab = 'recent' | 'history' | 'buys' | 'sells';
  // Your orders, as a pop-up: what is under way, and what finished.
  let { session, tab = $bindable(), recents, open, close }: {
    session: ExchangeSession; tab: Tab; /** Recent trades have no panel of their own in a small window. */ recents: boolean;
    open: (id: string) => void; close: () => void;
  } = $props();
  const d = display();
  const { t, settings } = d;
  let dialog = $state<HTMLDivElement>();
  let confirming = $state<string>();
  let problem = $state('');
  let busy = $state(false);

  const newest = (a: Order, b: Order) => b.created - a.created;
  const buys = $derived(session.orders.filter(o => o.role === 'buy' && !isFinished(o)).sort(newest));
  const sells = $derived(session.orders.filter(o => o.role === 'sell' && !isFinished(o)).sort(newest));
  const finished = $derived(session.orders.filter(isFinished).sort(newest));
  const tabs = $derived([
    ...(recents ? [{ id: 'recent' as Tab, label: t('Recents'), count: 0 }] : []),
    { id: 'history' as Tab, label: t('History'), count: 0 },
    { id: 'buys' as Tab, label: t('Open buys'), count: buys.length },
    { id: 'sells' as Tab, label: t('Open sells'), count: sells.length },
  ]);
  const shown = $derived(!recents && tab === 'recent' ? 'history' : tab);
  const list = $derived(shown === 'history' ? finished : shown === 'buys' ? buys : sells);

  onMount(() => { void tick().then(() => dialog?.focus()); });
  async function cancel(order: Order) {
    if (confirming !== order.id) { confirming = order.id; return; }
    busy = true; problem = '';
    try { await session.service.cancel(order.id); confirming = undefined; void session.refresh(); }
    catch (error) { problem = exchangeFailure(errorText(error), t).text; }
    finally { busy = false; }
  }
</script>

<div class="overlay">
  <button class="veil" tabindex="-1" aria-label={t('Close')} onclick={close}></button>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={t('Your orders')} tabindex="-1" bind:this={dialog}>
    <header>
      <h2>{t('Your orders')}</h2>
      <div class="tabs" role="group">
        {#each tabs as item (item.id)}
          <button type="button" aria-pressed={shown === item.id} onclick={() => tab = item.id}>{item.label}{#if item.count}<b>{item.count}</b>{/if}</button>
        {/each}
      </div>
      <button class="icon close" aria-label={t('Close')} onclick={close}><X size={15}/></button>
    </header>
    {#if session.recovered}
      <p class="note" role="status">
        <span>{d.format('Found {0} SOL left from an old buy order and sent it back to {1}.', session.recovered.sol, session.recovered.to)}</span>
        <button type="button" aria-label={t('Close')} onclick={() => session.dismissRecovered()}>×</button>
      </p>
    {/if}
    {#if shown === 'recent'}
      <div class="tape"><Trades {session} heading={false}/></div>
    {:else if !session.mine}
      <p class="none">{session.problem || ''}</p>
    {:else if !session.mine.signedIn}
      <p class="none">{t('Sign in to Orien Network under Community to use the exchange.')}</p>
    {:else if !list.length}
      <p class="none">{shown === 'history' ? t('No finished swaps yet') : shown === 'buys' ? t('No open buy orders') : t('No open sell orders')}</p>
    {:else}
      <ul>
        {#each list as order (order.id)}
          <li>
            <button class="line" onclick={() => open(order.id)}>
              <span class="title">{orderTitle(order, d)} <small>{approx(order.sol, session.money, session.rates, settings.language)}</small></span>
              <span class="stage">{stageLine(order, d)}</span>
            </button>
            {#if order.canCancel}
              <button class="action cancel" disabled={busy} onclick={() => cancel(order)} onblur={() => confirming = undefined}>
                {confirming === order.id ? t('Tap again to cancel') : t('Cancel')}</button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
    {#if problem}<p class="note" role="alert">{problem}</p>{/if}
  </div>
</div>

<style>
  .overlay { position: fixed; inset: 0; z-index: 14; display: grid; place-items: center; }
  .veil { position: absolute; inset: 0; width: 100%; height: 100%; background: #0006; backdrop-filter: blur(9px); -webkit-backdrop-filter: blur(9px); }
  .dialog { position: relative; outline: none; width: min(640px, 100vw - 48px); max-height: min(560px, 88vh); display: flex; flex-direction: column; overflow: hidden;
    background: var(--surface); border: 1px solid var(--stroke); border-radius: 24px; box-shadow: 0 24px 70px #0006; font-size: 13px; }
  header { display: flex; align-items: center; gap: 14px; padding: 14px 16px 12px 20px; border-bottom: 1px solid var(--divider); flex: none; }
  h2 { margin: 0; font-size: 15px; font-weight: 580; }
  .tabs { display: flex; gap: 2px; padding: 2px; border: 1px solid var(--divider); border-radius: 10px; background: var(--panel); }
  .tabs button { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 9px; border-radius: 8px; font-size: 12px; font-weight: 600; color: var(--dim); }
  .tabs button:hover { color: var(--ink); }
  .tabs button[aria-pressed=true] { background: var(--selected); color: var(--ink); }
  .tabs b { display: inline-grid; place-items: center; min-width: 17px; height: 17px; padding: 0 4px; border-radius: 9px; background: var(--selected); font-size: 10.5px; font-weight: 600; color: var(--ink); }
  .tabs [aria-pressed=true] b { background: var(--panel); }
  .close { margin-left: auto; width: 30px; height: 30px; border-radius: 50%; background: var(--selected); }
  ul { list-style: none; margin: 0; padding: 0; overflow-y: auto; overscroll-behavior: contain; }
  li { display: flex; align-items: center; gap: 12px; padding: 0 16px 0 0; border-top: 1px solid var(--divider); }
  li:first-child { border-top: 0; }
  .line { flex: 1; min-width: 0; display: grid; gap: 3px; padding: 13px 0 13px 20px; text-align: left; border-radius: 0; }
  li:hover { background: var(--selected); }
  .title { font-size: 13.5px; font-variant-numeric: tabular-nums; }
  .title small { font-size: 13.5px; color: var(--dim); margin-left: 2px; }
  .stage { font-size: 12px; color: var(--dim); overflow-wrap: anywhere; }
  .cancel { flex: none; min-height: 30px; border-radius: 999px; }
  .tape { min-height: 0; flex: 1; display: flex; }
  .tape :global(section) { width: 100%; }
  .none { margin: 0; padding: 40px 24px; text-align: center; color: var(--dim); font-size: 12.5px; }
  .note { display: flex; justify-content: space-between; gap: 10px; margin: 0; padding: 10px 20px; color: var(--quiet); font-size: 12.5px; overflow-wrap: anywhere; }
  .note button { color: var(--dim); }
</style>
