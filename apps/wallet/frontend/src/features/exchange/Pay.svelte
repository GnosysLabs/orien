<script lang="ts">
  import { onMount } from 'svelte';
  import { renderSVG } from 'uqr';
  import Check from '@lucide/svelte/icons/check';
  import { display } from '../../preferences.svelte.ts';
  import CopyButton from '../../components/CopyButton.svelte';
  import Mark from '../../components/Mark.svelte';
  import { errorText, shown, statusOf, validAddress, type Order } from '../../services/exchange.ts';
  import Loading from '../staking/Loading.svelte';
  import { exchangeFailure, moving, sample } from './copy.ts';
  import type { ExchangeSession } from './session.svelte.ts';

  let { session, order, back, mine }: { session: ExchangeSession; order?: Order; back: () => void; mine: () => void } = $props();
  const { t, format, settings } = display();
  let busy = $state(false);
  let issue = $state('');
  let qrFailed = $state(false);
  let confirming = $state(false);

  const address = $derived(order?.payAddress && validAddress(order.payAddress, sample()) ? order.payAddress : null);
  const qr = $derived.by(() => {
    const data = order?.payLink || address;
    if (!data) return null;
    try {
      let modules = 0;
      const svg = renderSVG(data, { ecc: 'Q', border: 4, onEncoded: result => modules = result.size });
      return { src: 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg), size: modules * Math.floor(200 / modules) };
    } catch { return null; }
  });
  const status = $derived(order ? statusOf(order) : undefined);
  // Three steps: payment, locking on Solana, live. Later ones include the earlier ones.
  const step = $derived(!order ? 0 : status === 'waiting' ? 0 : status === 'locking' ? 1 : 2);
  const steps = $derived([t('Waiting for payment'), t('Locking on Solana'), t('Live on the order book')]);
  const before = $derived(order?.expiry ? new Date(order.expiry * 1000).toLocaleTimeString(settings.language, { hour: 'numeric', minute: '2-digit' }) : '');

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
</script>

{#if !order}
  <p class="wait"><Loading/></p>
{:else if order.stage === 'cancelled'}
  <div class="blank"><b>{t('Cancelled')}</b>{#if order.cancelledWhy}<p>{order.cancelledWhy}</p>{/if}
    <button class="action" onclick={back}>{t('Back')}</button></div>
{:else}
  <section>
    <ol class="steps" aria-label={t('Order progress')}>
      {#each steps as label, i}
        <li class:done={i < step || (i === 2 && step === 2)} class:now={i === step && step < 2}>
          <span class="dot">{#if i < step || (i === 2 && step === 2)}<Check size={12} strokeWidth={3}/>{:else}{i + 1}{/if}</span>{label}
        </li>
      {/each}
    </ol>

    {#if status === 'waiting'}
      <div class="pay">
        <p class="big"><Mark unit="SOL" size={20}/><b>{shown(order.payAmount)}</b> SOL</p>
        <div class="line">
          <small>{t('Send exactly this amount')}</small>
          {#if order.payAmount}<CopyButton text={order.payAmount} label={t('Copy amount')}/>{/if}
        </div>
        {#if qr && !qrFailed}
          <img src={qr.src} alt={t('Payment address') + ' · SOL'} width={qr.size} height={qr.size} onerror={() => qrFailed = true}/>
        {:else}<p class="fine" role="status">{t('QR code unavailable. Copy the address below.')}</p>{/if}
        {#if address}
          <code dir="ltr">{address}</code>
          <div class="line"><small>{t('to this Solana address')}</small><CopyButton text={address} label={t('Copy address')}/></div>
        {/if}
        {#if order.arrived && order.arrived !== '0'}<p class="note" role="status">{format('Received so far: {0} of {1} SOL', shown(order.arrived), shown(order.payAmount))}</p>{/if}
        <p class="fine">{t('Pay from any Solana wallet. This wallet sees the payment by itself, and the order goes live without anything else from you.')}{#if before}{' '}{format('Pay before {0}.', before)}{/if}</p>
      </div>
    {:else if status === 'locking'}
      <p class="note" role="status"><Loading/> {t('Your payment arrived. Locking it on Solana so the order can go live.')}</p>
    {:else}
      <div class="blank">
        <span class="tick"><Check size={22} strokeWidth={2.6}/></span>
        <b>{t('Your order is live')}</b>
        <p>{format('{0} ORN for {1} SOL is on the order book. It fills by itself as people sell to it.', shown(order.orn), shown(order.sol))}</p>
        <button class="action primary" onclick={mine}>{t('My orders')}</button>
      </div>
    {/if}
    {#if order.problem}<p class="problem" role="alert">{order.problem}</p>{/if}
    {#if issue}<p class="problem" role="alert">{issue}</p>{/if}
    <div class="buttons">
      <button class="action" onclick={back}>{status === 'live' ? t('New order') : t('Back')}</button>
      {#if order.canCancel && status !== 'live'}
        <button class="action" disabled={busy} onclick={cancel}>{confirming ? t('Tap again to cancel') : t('Cancel order')}</button>
      {/if}
    </div>
  </section>
{/if}

<style>
  section { display: grid; gap: 18px; max-width: 460px; padding-top: 22px; }
  .steps { list-style: none; margin: 0; padding: 0; display: grid; gap: 10px; }
  .steps li { display: flex; align-items: center; gap: 10px; color: var(--dim); }
  .steps li.now { color: var(--ink); font-weight: 560; }
  .steps li.done { color: var(--ink); }
  .dot { display: grid; place-items: center; width: 22px; height: 22px; border-radius: 50%; background: var(--selected); font-size: 11.5px; }
  .done .dot { background: var(--good); color: var(--background); }
  .now .dot { background: var(--ink); color: var(--background); }
  .pay { display: grid; justify-items: center; gap: 10px; padding: 18px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 16px; text-align: center; }
  .big { display: flex; align-items: center; gap: 8px; margin: 0; font-size: 24px; letter-spacing: -.03em; color: var(--ink); font-variant-numeric: tabular-nums; }
  .big b { font-weight: 560; }
  .line { display: flex; align-items: center; gap: 6px; }
  img { background: white; border-radius: 9px; max-width: 100%; height: auto; margin-top: 4px; }
  code { font: 12.25px/1.7 ui-monospace, Menlo, monospace; color: var(--quiet); width: min(34ch, 100%); word-break: break-all; user-select: all; -webkit-user-select: all; }
  small { color: var(--dim); font-size: 12px; }
  p { color: var(--dim); font-size: 12.5px; line-height: 1.55; margin: 0; }
  .fine { max-width: 380px; }
  .note { display: flex; align-items: center; gap: 9px; }
  .wait { padding: 40px 0; text-align: center; }
  .problem { padding: 10px 12px; background: var(--surface); border-radius: 8px; color: var(--quiet); }
  .blank { display: grid; gap: 8px; justify-items: center; text-align: center; padding: 22px 0; }
  .blank b { font-size: 15px; font-weight: 560; }
  .blank p { max-width: 360px; margin-bottom: 8px; }
  .tick { display: grid; place-items: center; width: 46px; height: 46px; border-radius: 50%; background: var(--selected); color: var(--good); }
  .buttons { display: flex; gap: 8px; }
  .buttons .action { flex: 1; min-height: 38px; }
  .primary { background: var(--ink); color: var(--background); min-height: 38px; }
  .primary:enabled:hover { background: var(--accent); color: var(--background); }
</style>
