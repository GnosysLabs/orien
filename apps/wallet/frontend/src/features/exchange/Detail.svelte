<script lang="ts">
  import { onMount } from 'svelte';
  import { renderSVG } from 'uqr';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Check from '@lucide/svelte/icons/check';
  import { display } from '../../preferences.svelte.ts';
  import CopyButton from '../../components/CopyButton.svelte';
  import Mark from '../../components/Mark.svelte';
  import { errorText, pricePerOrn, shown, validAddress, type Order } from '../../services/exchange.ts';
  import { toUnits } from '../../services/staking.ts';
  import Loading from '../staking/Loading.svelte';
  import { approx, exchangeFailure, moving, sample, stageLine } from './copy.ts';
  import type { ExchangeSession } from './session.svelte.ts';

  // One order or sale: what it is, how far along, and what is asked of the person.
  let { session, order, back }: { session: ExchangeSession; order?: Order; back: () => void } = $props();
  const d = display();
  const { t, format, settings } = d;
  let busy = $state(false);
  let issue = $state('');
  let qrFailed = $state(false);
  let confirming = $state(false);
  let asking = $state(false);
  let password = $state('');

  const buying = $derived(order?.role === 'buy');
  const address = $derived(order?.payAddress && validAddress(order.payAddress, sample()) ? order.payAddress : null);
  const qr = $derived.by(() => {
    const data = order?.payLink || address;
    if (!data) return null;
    try {
      let modules = 0;
      const svg = renderSVG(data, { ecc: 'Q', border: 4, onEncoded: result => modules = result.size });
      return { src: 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg), size: modules * Math.floor(176 / modules) };
    } catch { return null; }
  });
  const paying = $derived(!!order && buying && order.stage === 'pay');
  const stopped = $derived(order?.stage === 'cancelled');
  // The checklist: where the order is in it. A buy order goes pay, locked, live, done; a sale reserve, lock, settle, done.
  const step = $derived.by(() => {
    if (!order) return 0;
    switch (order.stage) {
      case 'pay': case 'reserving': return 0;
      case 'opening': case 'registering': case 'locking': return 1;
      case 'open': return 3;
      case 'settling': case 'reporting': case 'cancelling': return 2;
      case 'done': return 4;
      default: return 1;
    }
  });
  const steps = $derived(buying
    ? [t('Waiting for payment'), t('Locking on Solana'), t('Live on the order book'), t('Done · ORN in your wallet')]
    : [t('Reserving the order'), t('Locking your ORN'), t('Finishing the sale'), t('Done · SOL in your Solana balance')]);
  const live = $derived(!!order && buying && order.stage === 'open');
  const before = $derived(order?.expiry ? new Date(order.expiry * 1000).toLocaleTimeString(settings.language, { hour: 'numeric', minute: '2-digit' }) : '');
  const price = $derived(order ? pricePerOrn(toUnits(order.orn), toUnits(order.sol)) : null);

  // While the order is moving, look more often than the page's usual pace.
  onMount(() => {
    const timer = setInterval(() => { if (!document.hidden && (!order || moving(order))) void session.refresh(); }, 6000);
    return () => clearInterval(timer);
  });
  async function cancel() {
    if (!order) return;
    if (!confirming) { confirming = true; return; }
    busy = true; issue = '';
    try { await session.service.cancel(order.id); void session.refresh(); confirming = false; }
    catch (error) { issue = exchangeFailure(errorText(error), t).text; }
    finally { busy = false; }
  }
  async function finish() {
    if (!order) return;
    busy = true; issue = '';
    try { await session.service.finish(order.id, asking ? password : null); password = ''; asking = false; void session.refresh(); }
    catch (error) {
      const failure = exchangeFailure(errorText(error), t);
      if (failure.ask) asking = true;
      issue = failure.text;
    } finally { busy = false; }
  }
</script>

<section>
  <header>
    <button class="back" onclick={back}><ArrowLeft size={15}/>{t('Back to Exchange')}</button>
    <h2>{buying ? t('Buying ORN') : t('Selling ORN')}</h2>
  </header>
  {#if !order}
    <p class="wait"><Loading/></p>
  {:else}
    <div class="body">
      <dl class="review">
        <div><dt>{buying ? t('ORN to buy') : t('ORN to sell')}</dt><dd>{shown(order.orn)} ORN</dd></div>
        <div><dt>{buying ? t('SOL you pay') : t('You get')}</dt>
          <dd>{shown(order.sol)} SOL <small>{approx(order.sol, session.money, session.rates, settings.language)}</small></dd></div>
        {#if price}<div><dt>{t('Price per ORN')}</dt><dd>{price} SOL</dd></div>{/if}
        {#if order.other}<div><dt>{buying ? t('Seller') : t('Buyer')}</dt><dd>{order.other}</dd></div>{/if}
      </dl>

      <ol class="steps" aria-label={t('Order progress')}>
        {#each steps as label, i}
          <li class:done={i < step} class:now={i === step && !stopped && !live}>
            <span class="dot">{#if i < step}<Check size={12} strokeWidth={3}/>{:else}{i + 1}{/if}</span>{label}
          </li>
        {/each}
      </ol>

      <p class="status" class:good={live || order.stage === 'done'} role="status">
        {#if stopped}{t('Stopped')}
        {:else if order.stage === 'done'}{t('✓ Complete')}
        {:else if live}{t('✓ Live on the order book (safe to leave)')}
        {:else}{#if !paying}<Loading/>{/if}{stageLine(order, d)}{/if}
      </p>
      {#if stopped && order.cancelledWhy}<p class="fine">{order.cancelledWhy}</p>{/if}
      {#if live && order.ornBought}<p class="fine">{format('{0} of {1} ORN bought', shown(order.ornBought), shown(order.orn))}</p>{/if}

      {#if paying}
        <div class="pay">
          <p class="big"><Mark unit="SOL" size={20}/><b>{shown(order.payAmount)}</b> SOL</p>
          <div class="line"><small>{t('Send exactly this amount')}</small>{#if order.payAmount}<CopyButton text={order.payAmount} label={t('Copy amount')}/>{/if}</div>
          {#if qr && !qrFailed}
            <img src={qr.src} alt={t('Payment address') + ' · SOL'} width={qr.size} height={qr.size} onerror={() => qrFailed = true}/>
          {:else}<p class="fine" role="status">{t('QR code unavailable. Copy the address below.')}</p>{/if}
          {#if address}
            <code dir="ltr">{address}</code>
            <div class="line"><small>{t('to this Solana address')}</small><CopyButton text={address} label={t('Copy address')}/></div>
          {/if}
          {#if order.arrived && order.arrived !== '0'}<p class="fine" role="status">{format('Received so far: {0} of {1} SOL', shown(order.arrived), shown(order.payAmount))}</p>{/if}
          <p class="fine">{t('Pay from any Solana wallet. This wallet sees the payment by itself, and the order goes live without anything else from you.')}{#if before}{' '}{format('Pay before {0}.', before)}{/if}</p>
        </div>
      {:else if buying && order.stage === 'opening'}
        <p class="fine">{t('Your payment arrived. Locking it on Solana so the order can go live.')}</p>
      {:else if live}
        <p class="fine">{format('{0} ORN for {1} SOL is on the order book. It fills by itself as people sell to it.', shown(order.orn), shown(order.sol))}</p>
      {/if}

      {#if order.problem && !order.finished}<p class="problem" role="alert">{order.problem}</p>{/if}
      {#if asking}
        <label class="pw"><span>{t('Wallet password')}</span>
          <input type="password" bind:value={password} autocomplete="current-password" disabled={busy}
            onkeydown={e => { if (e.key === 'Enter') void finish(); }}/></label>
      {/if}
      {#if issue}<p class="problem" role="alert">{issue}</p>{/if}

      <div class="buttons">
        {#if order.needsApproval}<button class="action primary" disabled={busy} onclick={finish}>{t('Finish')}</button>{/if}
        {#if order.canCancel}
          <button class="action" disabled={busy} onclick={cancel} onblur={() => confirming = false}>
            {confirming ? t('Tap again to cancel') : live ? t('Cancel buy order & return SOL') : t('Cancel buy order')}</button>
        {/if}
        <button class="action" class:primary={order.finished || live} onclick={back}>{order.finished ? t('Done') : t('Back to Exchange')}</button>
      </div>
    </div>
  {/if}
</section>

<style>
  section { height: 100%; overflow-y: auto; display: flex; flex-direction: column; font-size: 13px; }
  header { display: flex; align-items: center; gap: 14px; padding: 14px 20px; border-bottom: 1px solid var(--divider); flex: none; }
  .back { display: inline-flex; align-items: center; gap: 6px; height: 30px; padding: 0 12px 0 8px; border-radius: 999px; background: var(--panel); border: 1px solid var(--stroke); font-size: 12.5px; font-weight: 560; color: var(--quiet); }
  .back:hover { color: var(--ink); }
  h2 { margin: 0; font-size: 15px; font-weight: 580; }
  .body { width: min(520px, 100%); margin: 0 auto; padding: 26px 20px 32px; display: grid; gap: 18px; align-content: start; }
  .review { margin: 0; display: grid; border: 1px solid var(--stroke); border-radius: 14px; background: var(--panel); }
  .review div { display: flex; justify-content: space-between; gap: 14px; padding: 11px 14px; border-top: 1px solid var(--divider); }
  .review div:first-child { border-top: 0; }
  dt { color: var(--dim); }
  dd { margin: 0; text-align: right; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  dd small { color: var(--dim); font-size: 13px; }
  .steps { list-style: none; margin: 0; padding: 0; display: grid; gap: 11px; }
  .steps li { display: flex; align-items: center; gap: 10px; color: var(--dim); }
  .steps li.now { color: var(--ink); font-weight: 560; }
  .steps li.done { color: var(--ink); }
  .dot { display: grid; place-items: center; width: 22px; height: 22px; border-radius: 50%; background: var(--selected); font-size: 11.5px; }
  .done .dot { background: var(--good); color: var(--background); }
  .now .dot { background: var(--ink); color: var(--background); }
  .status { margin: 0; display: flex; align-items: center; gap: 9px; padding: 11px 14px; border-radius: 12px; background: var(--panel); border: 1px solid var(--stroke); font-weight: 540; color: var(--ink); }
  .status.good { color: var(--good); }
  .pay { display: grid; justify-items: center; gap: 10px; padding: 18px; background: var(--panel); border: 1px solid var(--stroke); border-radius: 16px; text-align: center; }
  .big { display: flex; align-items: center; gap: 8px; margin: 0; font-size: 24px; letter-spacing: -.03em; color: var(--ink); font-variant-numeric: tabular-nums; }
  .big b { font-weight: 560; }
  .line { display: flex; align-items: center; gap: 6px; }
  img { background: white; border-radius: 9px; max-width: 100%; height: auto; margin-top: 4px; }
  code { font: 12.25px/1.7 ui-monospace, Menlo, monospace; color: var(--quiet); width: min(34ch, 100%); word-break: break-all; user-select: all; -webkit-user-select: all; }
  small { color: var(--dim); font-size: 12px; }
  .fine { margin: 0; color: var(--dim); font-size: 12.5px; line-height: 1.55; max-width: 400px; }
  .pay .fine { max-width: 380px; }
  .wait { padding: 60px 0; text-align: center; }
  .problem { margin: 0; padding: 10px 12px; background: var(--panel); border-radius: 8px; color: var(--quiet); line-height: 1.5; overflow-wrap: anywhere; }
  .pw { display: grid; gap: 5px; font-size: 12.5px; color: var(--quiet); }
  .pw input { padding: 9px 10px; background: var(--panel); border: 1px solid var(--stroke); border-radius: 8px; color: var(--ink); font: inherit; outline: none; }
  .pw input:focus { border-color: var(--accent); }
  .buttons { display: flex; gap: 8px; flex-wrap: wrap; }
  .buttons .action { flex: 1; min-height: 38px; }
  .primary { background: var(--ink); color: var(--background); }
  .primary:enabled:hover { background: var(--accent); color: var(--background); }
</style>
