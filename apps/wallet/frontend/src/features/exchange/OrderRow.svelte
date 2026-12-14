<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { awaitingPayment, errorText, isFinished, progress, shown, statusOf, type Order } from '../../services/exchange.ts';
  import { exchangeFailure, statusLabel } from './copy.ts';
  import type { ExchangeSession } from './session.svelte.ts';

  let { session, order, pay }: { session: ExchangeSession; order: Order; pay: (id: string) => void } = $props();
  const { t, format, settings } = display();
  let busy = $state(false);
  let confirming = $state(false);
  let asking = $state(false);
  let password = $state('');
  let issue = $state('');

  const buying = $derived(order.role === 'buy');
  const off = $derived(isFinished(order));
  const percent = $derived(progress(order));
  const when = $derived(new Date(order.created * 1000).toLocaleDateString(settings.language, { month: 'short', day: 'numeric' }));

  async function cancel() {
    if (!confirming) { confirming = true; return; }
    busy = true; issue = '';
    try { await session.service.cancel(order.id); confirming = false; void session.refresh(); }
    catch (error) { issue = exchangeFailure(errorText(error), t).text; }
    finally { busy = false; }
  }
  async function finish() {
    busy = true; issue = '';
    try { await session.service.finish(order.id, asking ? password : null); password = ''; asking = false; void session.refresh(); }
    catch (error) {
      const failure = exchangeFailure(errorText(error), t);
      if (failure.ask) asking = true;
      issue = failure.text;
    } finally { busy = false; }
  }
</script>

<li class:off>
  <div class="top">
    <div>
      <b>{buying ? format('Buying {0} ORN', shown(order.orn)) : format('Selling {0} ORN', shown(order.orn))}</b>
      <small>{buying ? format('for {0} SOL', shown(order.sol)) : format('You get {0} SOL', shown(order.sol))} · {when}</small>
    </div>
    <span class="status">{statusLabel(statusOf(order), t)}</span>
  </div>
  {#if buying && !off && order.stage !== 'pay'}
    <div class="bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={percent}
      aria-label={t('Bought so far')}><i style:width={percent + '%'}></i></div>
    <small>{format('{0} of {1} ORN bought', shown(order.ornBought ?? '0'), shown(order.orn))}</small>
  {:else if buying && off && order.ornBought}
    <small>{format('{0} of {1} ORN bought', shown(order.ornBought), shown(order.orn))}</small>
  {/if}
  {#if order.other}<small>{format('With {0}', order.other)}</small>{/if}
  {#if order.cancelledWhy}<p class="problem">{order.cancelledWhy}</p>{/if}
  {#if order.problem && !off}<p class="problem" role="alert">{order.problem}</p>{/if}
  {#if asking}
    <label class="pw"><span>{t('Wallet password')}</span>
      <input type="password" bind:value={password} autocomplete="current-password" disabled={busy}
        onkeydown={e => { if (e.key === 'Enter') void finish(); }}/></label>
  {/if}
  {#if issue}<p class="problem" role="alert">{issue}</p>{/if}
  {#if !off}
    <div class="acts">
      {#if awaitingPayment(order)}<button class="action primary" onclick={() => pay(order.id)}>{t('Pay')}</button>{/if}
      {#if order.needsApproval}<button class="action primary" disabled={busy} onclick={finish}>{t('Finish')}</button>{/if}
      {#if order.canCancel}
        <button class="action" disabled={busy} onclick={cancel} onblur={() => confirming = false}>{confirming ? t('Tap again to cancel') : t('Cancel order')}</button>
      {/if}
    </div>
  {/if}
</li>

<style>
  li { display: grid; gap: 8px; padding: 12px 16px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 14px; }
  li.off { opacity: .6; }
  .top { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; }
  .top div { display: grid; min-width: 0; }
  b { font-weight: 600; font-variant-numeric: tabular-nums; }
  small { color: var(--dim); font-size: 12px; overflow-wrap: anywhere; }
  .status { flex: none; font-size: 11.5px; padding: 2px 8px; border-radius: 999px; background: var(--selected); color: var(--quiet); }
  .bar { height: 5px; border-radius: 3px; background: var(--selected); overflow: hidden; }
  .bar i { display: block; height: 100%; background: var(--good); }
  .problem { margin: 0; padding: 8px 10px; background: var(--panel); border-radius: 8px; color: var(--quiet); font-size: 12.5px; line-height: 1.5; overflow-wrap: anywhere; }
  .pw { display: grid; gap: 5px; font-size: 12.5px; color: var(--quiet); }
  .pw input { padding: 9px 10px; background: var(--panel); border: 1px solid var(--stroke); border-radius: 8px; color: var(--ink); font: inherit; outline: none; }
  .pw input:focus { border-color: var(--accent); }
  .acts { display: flex; gap: 8px; justify-content: flex-end; }
  .acts .action { min-height: 34px; }
  .primary { background: var(--ink); color: var(--background); }
  .primary:enabled:hover { background: var(--accent); color: var(--background); }
</style>
