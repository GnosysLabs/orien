<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import { display } from '../../preferences.svelte.ts';
  import { awaitingPayment, type Offer } from '../../services/exchange.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import Book from './Book.svelte';
  import Buy from './Buy.svelte';
  import MyOrders from './MyOrders.svelte';
  import SellSheet from './SellSheet.svelte';
  import type { ExchangeSession } from './session.svelte.ts';

  let { session, snapshot, menu, banner, exit, refreshWallet }: {
    session: ExchangeSession; snapshot: Snapshot; menu: Snippet; banner?: Snippet<[boolean?, boolean?]>;
    exit: () => void; refreshWallet?: () => Promise<void> | undefined;
  } = $props();
  const { t } = display();
  let tab = $state<'book' | 'buy' | 'mine'>('book');
  let sell = $state.raw<Offer>();
  const waiting = $derived(session.orders.filter(awaitingPayment).length);
  const own = $derived(snapshot.solanaAddress);

  export function refresh() { void session.refresh(); }
  export function keyboard(event: KeyboardEvent) {
    if (event.key !== 'Escape' || sell) return;
    event.preventDefault();
    exit();
  }
  onMount(() => {
    session.start();
    return () => session.stop();
  });
  function pay(id: string) { session.paying = id; tab = 'buy'; }
</script>

<div class="exchange">
  <header data-tauri-drag-region>
    {@render menu()}
    <h1><ArrowLeftRight size={17}/>{t('Orien Exchange')}</h1>
    <div class="drag" data-tauri-drag-region></div>
    {@render banner?.(session.loading)}
  </header>
  <main>
    <nav aria-label={t('Orien Exchange')}>
      <button aria-pressed={tab === 'book'} onclick={() => tab = 'book'}>{t('Order book')}</button>
      <button aria-pressed={tab === 'buy'} onclick={() => tab = 'buy'}>{t('Buy ORN')}</button>
      <button aria-pressed={tab === 'mine'} onclick={() => tab = 'mine'}>{t('My orders')}{#if waiting}{' · ' + waiting}{/if}</button>
    </nav>
    {#if tab === 'book'}
      <Book {session} sell={offer => sell = offer}/>
    {:else if tab === 'buy'}
      <Buy {session} refund={own} mine={() => { session.paying = undefined; tab = 'mine'; }}/>
    {:else}
      <MyOrders {session} {pay}/>
    {/if}
  </main>
</div>

{#if sell}
  <SellSheet {session} offer={sell} balance={snapshot.overview.balance} payout={own} close={() => sell = undefined}
    done={() => { sell = undefined; tab = 'mine'; void refreshWallet?.(); }}/>
{/if}

<style>
  .exchange { height: 100%; display: grid; grid-template-rows: 50px minmax(0, 1fr); font-size: 13px; }
  header, h1 { display: flex; align-items: center; gap: 9px; }
  header { border-bottom: 1px solid var(--stroke); padding: 0 20px 0 var(--traffic, 26px); color: var(--dim); }
  .drag { flex: 1; align-self: stretch; }
  h1 { color: var(--ink); font-weight: 540; font-size: 13px; }
  main { overflow: auto; margin-left: var(--inset, 0px); padding: 0 clamp(22px, 3vw, 54px) 32px; }
  nav { display: flex; gap: 25px; border-bottom: 1px solid var(--stroke); flex-wrap: wrap; color: var(--dim); }
  nav button { min-height: 45px; font-weight: 490; position: relative; }
  nav button:hover, nav button[aria-pressed=true] { color: var(--ink); }
  nav button[aria-pressed=true]::after { content: ''; position: absolute; inset: auto 0 -1px; background: var(--accent); height: 2px; }
</style>
