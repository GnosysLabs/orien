<script lang="ts">
  import { onMount } from 'svelte';
  import { renderSVG } from 'uqr';
  import Check from '@lucide/svelte/icons/check';
  import Circle from '@lucide/svelte/icons/circle';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import { display } from '../../preferences.svelte.ts';
  import CopyButton from '../../components/CopyButton.svelte';
  import Mark from '../../components/Mark.svelte';
  import { errorText, orderSale, pricePerOrn, shown, validAddress, type Order } from '../../services/exchange.ts';
  import { toUnits } from '../../services/staking.ts';
  import Loading from '../../components/Loading.svelte';
  import { cancelButton, cancelStatus, idle, stopAsking, tapCancel } from './cancelling.ts';
  import { approx, exchangeFailure, LOCKS, moving, saleLine, saleNote, sample, stageLine } from './copy.ts';
  import { engineText } from './engine.ts';
  import { heldStatus, isHeld, isSelling } from './held.ts';
  import Going from './Going.svelte';
  import Held from './Held.svelte';
  import type { ExchangeSession } from './session.svelte.ts';
  import { cardOf } from './share.ts';
  import ShareOffer from './ShareOffer.svelte';

  // One order or sale: what it is, how far along, and what is asked of the person.
  let { session, order, gone = false, back }: { session: ExchangeSession; order?: Order; /** It is no longer among the wallet's orders. */ gone?: boolean; back: () => void } = $props();
  const d = display();
  const { t, format, settings } = d;
  let busy = $state(false);
  let issue = $state('');
  let qrFailed = $state(false);
  let asking = $state(false);
  let password = $state('');
  /** Cancelled from this page: said at once, before the list catches up. */
  let cancelling = $state(idle());

  const buying = $derived(order?.role === 'buy');
  const offer = $derived(order?.kind === 'offer');
  const selling = $derived(order?.role === 'sell');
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
  // Paying: a buy order waiting for its SOL, or a taken offer the wallet is
  // paying (it pays as soon as the offer is taken).
  const paying = $derived(!!order && buying && (order.stage === 'pay' || (offer && order.stage === 'waiting' && (order.fromWallet || !!order.shortBy))));
  const stopped = $derived(order?.stage === 'cancelled' || (gone && order?.locked && order.stage === 'returning') || (!!order && cancelling.done.includes(order.id)));
  /** A sell order with its ORN locked: where it stands, from the cancel on as on their way back. */
  const going = $derived.by(() => {
    const stage = order && orderSale(order, session.offers);
    return stage && order && cancelling.done.includes(order.id) ? 'returning' : stage;
  });
  /** Its ORN are back: such an order leaves the list. */
  const returned = $derived(gone && going === 'returning');
  const sale = $derived(returned ? undefined : going);
  const said = $derived(order && !going ? cancelStatus(cancelling, order.id, order.stage) : null);
  const card = $derived(order && !stopped && !said && sale !== 'returning' ? cardOf(order, session.offers, session.book?.offers ?? []) : undefined);
  const button = $derived(order?.canCancel && !stopped && sale !== 'returning' ? cancelButton(cancelling, order.id, 'Cancel') : null);
  // A take whose SOL is going back: the ORN never arrive, so no step is under way.
  const halted = $derived(stopped || order?.stage === 'refunding' || sale === 'returning');
  /** On its way to the public order book, where nobody else can see it yet. */
  const listing = $derived(order && !stopped && !said && sale !== 'returning' ? session.listing(order) : undefined);
  // The checklist: where the order is in it, one line per thing that happens, so every
  // check is ticked as it happens. i < step: done; i === step: under way.
  const step = $derived.by(() => {
    if (!order) return 0;
    const at = (stages: Record<string, number>, otherwise: number) => stages[order.stage] ?? otherwise;
    if (order.stage === 'open' && listing) return order.locked ? 1 : 2;
    if (order.locked) return at({ locking: 0, open: 2, returning: 1, paying: 2, done: 4 }, 0);
    if (offer && selling) return at({ open: 0, approve: 1, locking: 1, reply: 2, paying: 2, claiming: 3, done: 4 }, 1);
    if (offer) return at({ waiting: 0, pay: 1, locking: 1, confirming: 2, claim: 3, refunding: 2, done: 4 }, 0);
    if (buying) return at({ pay: 0, opening: 1, registering: 2, open: 3, settling: 3, cancelling: 3, done: 4 }, 1);
    return at({ reserving: 0, locking: 1, settling: 2, reporting: 2, cancelling: 2, done: 4 }, 1);
  });
  const steps = $derived(order?.locked
    ? [t('Locking your ORN'), t('Live on the order book'), t('SOL arrives in your Solana balance')]
    : offer && selling
    ? [t('Posted · waiting for a buyer'), t('A buyer took it · locking your ORN'), t('The buyer locks their SOL'), t('SOL arrives in your Solana balance')]
    : offer
    ? [t('The seller locks their ORN'), t('Your SOL is locked for the seller'), t('The seller takes the SOL'), t('Your ORN arrive in your wallet')]
    : buying
    ? [t('Waiting for payment'), t('Locking on Solana'), t('Live on the order book'), t('Done · ORN in your wallet')]
    : [t('Reserving the order'), t('Locking your ORN'), t('Finishing the sale'), t('Done · SOL in your Solana balance')]);
  const live = $derived(!!order && buying && order.kind !== 'offer' && order.stage === 'open' && !listing);
  /** Nothing is waited for from this wallet: it can be closed. */
  const resting = $derived(live || (sale === 'open' && !listing));
  const before = $derived(order?.expiry ? new Date(order.expiry * 1000).toLocaleTimeString(settings.language, { hour: 'numeric', minute: '2-digit' }) : '');
  const price = $derived(order ? pricePerOrn(toUnits(order.orn), toUnits(order.sol)) : null);

  // While the order is moving, look more often than the page's usual pace.
  onMount(() => {
    const timer = setInterval(() => { if (!document.hidden && (!order || moving(order))) void session.refresh(); }, 6000);
    return () => clearInterval(timer);
  });
  async function cancel() {
    if (!order) return;
    issue = '';
    const id = order.id;
    const failed = await tapCancel(() => cancelling, id, () => session.service.cancel(id), next => cancelling = next);
    if (failed !== null) issue = exchangeFailure(errorText(failed), d).text;
    else if (cancelling.done.includes(id)) void session.refresh();
  }
  async function finish() {
    if (!order) return;
    busy = true; issue = '';
    try {
      if (order.kind === 'offer') await session.service.finishOffer(order.id, asking ? password : null);
      else await session.service.finish(order.id, asking ? password : null); password = ''; asking = false; void session.refresh(); }
    catch (error) {
      const failure = exchangeFailure(errorText(error), d);
      if (failure.ask) asking = true;
      issue = failure.text;
    } finally { busy = false; }
  }
</script>

{#if !order}
  <p class="wait"><Loading/></p>
{:else}
  <div class="page">
    <dl class="facts">
      <div><dt>{buying ? t('ORN to buy') : t('ORN to sell')}</dt><dd>{shown(order.orn)} <small>ORN</small></dd></div>
      <div><dt>{buying ? t('SOL you pay') : t('You get')}</dt><dd>{shown(order.sol)} <small>SOL</small></dd></div>
      <div><dt>{t('Total')}</dt><dd>{approx(order.sol, session.money, session.rates, settings.language).replace('≈ ', '') || '—'}</dd></div>
      <div><dt>{t('Price per ORN')}</dt><dd>{price ?? '—'} <small>SOL</small></dd></div>
    </dl>

    <div class="cols" class:single={!paying && !live}>
      <section class="progress">
        <header><strong>{t('Order progress')}</strong></header>
        <ol class="steps">
          {#each steps as label, i}
            <li class:done={i < step} class:now={i === step && !halted && !resting}>
              {#if i < step}<Check size={15}/>{:else if i === step && !halted && !resting}<LoaderCircle size={15} class="spin"/>{:else}<Circle size={15}/>{/if}
              <span>{label}</span>
            </li>
          {/each}
        </ol>
        <p class="status" class:good={resting || order.stage === 'done'} role="status">
          {#if listing}<Going {listing}/>
          {:else if sale && (sale !== 'open' || order.needsApproval)}{saleLine(sale, order, d)}
          {:else if said}{t(said)}
          {:else if stopped}{t('Stopped')}
          {:else if order.stage === 'done'}{t('✓ Complete')}
          {:else if resting}{t('✓ Live on the order book (safe to leave)')}
          {:else if isHeld(order)}{t(heldStatus(order, Date.now() / 1000))}
          {:else}{stageLine(order, d)}{/if}
        </p>
        {#if returned}<p class="fine">{t('Your ORN are back in your balance.')}</p>
        {:else if sale === 'returning' || (sale && (cancelling.confirming === order.id || cancelling.working.includes(order.id)))}{#if !order.problem}<p class="fine">{saleNote(order, d)}</p>{/if}
        {:else if sale}<p class="fine">{t(LOCKS)}</p>{/if}
        {#if !said && !stopped && (isHeld(order) || isSelling(order))}<div class="about"><Held {order}/></div>{/if}
        {#if stopped && order.cancelledWhy}<p class="fine">{engineText(order.cancelledWhy, d)}</p>{/if}
        {#if live && order.ornBought}<p class="fine">{format('{0} of {1} ORN bought', shown(order.ornBought), shown(order.orn))}</p>{/if}
        {#if buying && order.stage === 'opening'}
          <p class="fine">{t('Your payment arrived. Locking it on Solana so the order can go live.')}</p>
        {:else if live}
          <p class="fine">{format('{0} ORN for {1} SOL is on the order book. It fills by itself as people sell to it.', shown(order.orn), shown(order.sol))}</p>
        {/if}
        {#if buying && listing && listing.step !== 'paying'}
          <p class="fine">{t('Keep Orien Wallet open until the order is on the order book.')}</p>
        {/if}
        {#if order.problem && !order.finished}<p class="problem" role="alert">{engineText(order.problem, d)}</p>{/if}
        {#if asking}
          <label class="field"><span>{t('Wallet password')}</span>
            <input type="password" bind:value={password} autocomplete="current-password" disabled={busy}
              onkeydown={e => { if (e.key === 'Enter') void finish(); }}/></label>
        {/if}
        {#if issue}<p class="problem" role="alert">{issue}</p>{/if}
        <div class="buttons">
          {#if order.needsApproval}<button class="action primary" disabled={busy} onclick={finish}>{t('Finish')}</button>{/if}
          {#if card}<ShareOffer offer={card} solana={session.rates}/>{/if}
          {#if button}
            <button class="action" disabled={busy || button.disabled} aria-busy={cancelling.working.includes(order.id)} onclick={cancel} onblur={() => cancelling = stopAsking(cancelling, order.id)}>
              {button.label !== 'Cancel' ? t(button.label) : order.kind === 'offer' ? t('Cancel order') : live ? t('Cancel buy order & return SOL') : t('Cancel buy order')}</button>
          {/if}
          <button class="action" class:primary={order.finished || resting || stopped} onclick={back}>{order.finished || stopped ? t('Done') : t('Back to Exchange')}</button>
        </div>
      </section>

      {#if paying && order.fromWallet}
        <aside class="pay">
          <header><strong>{t('Paying from your wallet')}</strong></header>
          <p class="big"><Mark unit="SOL" size={20}/><b>{shown(order.payAmount)}</b> <small>SOL</small></p>
          <p class="fine">{t('This wallet sends the SOL from its own Solana balance. There is nothing to copy or send.')}</p>
        </aside>
      {:else if paying && order.shortBy}
        <aside class="pay">
          <header><strong>{t('Add SOL to this wallet')}</strong>{#if order.payAmount}<CopyButton text={order.payAmount} label={t('Copy amount')}/>{/if}</header>
          <p class="big"><Mark unit="SOL" size={20}/><b>{shown(order.payAmount)}</b> <small>SOL</small></p>
          {#if qr && !qrFailed}
            <img src={qr.src} alt={t('Payment address') + ' · SOL'} width={qr.size} height={qr.size} onerror={() => qrFailed = true}/>
          {:else}<p class="fine" role="status">{t('QR code unavailable. Copy the address below.')}</p>{/if}
          {#if address}
            <div class="line"><small>{t("to this wallet's Solana address")}</small><CopyButton text={address} label={t('Copy address')}/></div>
            <code dir="ltr">{address}</code>
          {/if}
          <p class="fine">{t("This wallet's Solana balance is short. Once the SOL arrives, this app pays by itself.")}{#if before}{' '}{format('Add it before {0}.', before)}{/if}</p>
        </aside>
      {:else if paying}
        <aside class="pay">
          <header><strong>{t('Send exactly this amount')}</strong>{#if order.payAmount}<CopyButton text={order.payAmount} label={t('Copy amount')}/>{/if}</header>
          <p class="big"><Mark unit="SOL" size={20}/><b>{shown(order.payAmount)}</b> <small>SOL</small></p>
          {#if qr && !qrFailed}
            <img src={qr.src} alt={t('Payment address') + ' · SOL'} width={qr.size} height={qr.size} onerror={() => qrFailed = true}/>
          {:else}<p class="fine" role="status">{t('QR code unavailable. Copy the address below.')}</p>{/if}
          {#if address}
            <div class="line"><small>{t('to this Solana address')}</small><CopyButton text={address} label={t('Copy address')}/></div>
            <code dir="ltr">{address}</code>
          {/if}
          {#if order.arrived && order.arrived !== '0'}<p class="fine" role="status">{format('Received so far: {0} of {1} SOL', shown(order.arrived), shown(order.payAmount))}</p>{/if}
          <p class="fine">{t('Pay from any Solana wallet. This wallet sees the payment by itself, and the order goes live without anything else from you.')}{#if before}{' '}{format('Pay before {0}.', before)}{/if}</p>
        </aside>
      {/if}
    </div>
  </div>
{/if}

<style>
  .page { height: 100%; overflow-y: auto; display: flex; flex-direction: column; font-size: 13px; font-variant-numeric: tabular-nums; }
  .wait { margin: 0; padding: 60px 0; text-align: center; }
  .facts { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); padding: 20px 0 18px; border-bottom: 1px solid var(--stroke); margin: 0; flex: none; }
  .facts div { padding-left: clamp(16px, 2.4vw, 42px); }
  .facts div:first-child { padding-left: var(--gx); }
  .facts div + div { border-left: 1px solid var(--stroke); }
  dt { font-size: 12.5px; color: var(--dim); margin-bottom: 5px; }
  dd { margin: 0; font-size: clamp(20px, 1.9vw, 26px); font-weight: 505; line-height: 1.27; letter-spacing: -.035em; color: var(--ink); overflow-wrap: anywhere; }
  dd small { color: var(--dim); font-size: 14px; font-weight: 430; letter-spacing: -.01em; }
  .cols { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); align-items: stretch; }
  .cols.single { grid-template-columns: minmax(0, 1fr); }
  .progress { border-right: 1px solid var(--stroke); }
  .single .progress { border-right: 0; }
  section, aside { display: flex; flex-direction: column; min-width: 0; align-content: start; }
  header { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 14px var(--gx) 10px; }
  header strong { font-size: 13px; font-weight: 520; color: var(--ink); }
  .steps { list-style: none; margin: 0; padding: 0; }
  .steps li { display: flex; align-items: center; gap: 12px; min-height: 44px; padding: 0 var(--gx); border-top: 1px solid var(--divider); color: var(--dim); }
  .steps li.now, .steps li.done { color: var(--ink); }
  .steps li.done :global(svg) { color: var(--good); }
  .steps :global(.spin) { animation: spin 1s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .status { margin: 0; padding: 12px var(--gx); border-top: 1px solid var(--divider); border-bottom: 1px solid var(--divider); font-weight: 520; color: var(--ink); }
  .status.good { color: var(--good); }
  .fine { margin: 0; padding: 10px var(--gx) 0; color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  .about { padding: 14px var(--gx) 0; }
  .problem { margin: 0; padding: 10px var(--gx) 0; color: var(--quiet); line-height: 1.5; overflow-wrap: anywhere; }
  .field { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 42px; margin: 10px var(--gx) 0; border-bottom: 1px solid var(--divider); color: var(--dim); }
  .field input { flex: 1; min-width: 0; text-align: right; outline: none; color: var(--ink); }
  .buttons { display: flex; gap: 8px; flex-wrap: wrap; padding: 16px var(--gx) var(--gx); }
  .primary { color: var(--background); background: var(--ink); border-color: var(--ink); }
  .primary:enabled:hover { background: var(--quiet); color: var(--background); }
  .pay { align-items: stretch; }
  .pay > :not(header) { margin-inline: var(--gx); padding-inline: 0; }
  .big { display: flex; align-items: center; gap: 8px; margin: 0; padding: 4px 0 14px; font-size: 26px; letter-spacing: -.035em; font-weight: 505; color: var(--ink); }
  .big b { font-weight: 505; }
  .big small { color: var(--dim); font-size: 15px; font-weight: 430; }
  .pay img { align-self: start; background: white; border-radius: 6px; max-width: 100%; height: auto; margin-bottom: 14px; }
  .line { display: flex; align-items: center; justify-content: space-between; gap: 6px; padding-top: 12px; border-top: 1px solid var(--divider); }
  small { color: var(--dim); font-size: 12px; }
  code { font: 12px/1.7 ui-monospace, Menlo, monospace; color: var(--quiet); word-break: break-all; user-select: all; -webkit-user-select: all; padding-bottom: 6px; }
  @container (max-width: 760px) {
    .facts { grid-template-columns: repeat(2, minmax(0, 1fr)); row-gap: 14px; }
    .facts div:nth-child(3) { border-left: 0; padding-left: var(--gx); }
    .cols { grid-template-columns: minmax(0, 1fr); }
    .progress { border-right: 0; border-bottom: 1px solid var(--stroke); }
  }
</style>
