<script lang="ts">
  import { portal } from '../../platform.ts';
  import { untrack } from 'svelte';
  import History from '@lucide/svelte/icons/history';
  import Share from '@lucide/svelte/icons/share';
  import Modal from '../../components/Modal.svelte';
  import Party from '../../components/Party.svelte';
  import type { CollectableRow, CommunityClient } from '../../services/community.ts';
  import { confirmed, current, reviewTip, unavailable, type Tip, type TipReview } from '../community/tips.ts';
  import { fromOrn, priceUnits, toOrn } from './collections.ts';
  import { checkout, settled, type Pay, type Purchase, type Receipt } from './pay.ts';
  import { display } from '../../preferences.svelte.ts';

  // Who owns one collectable and what it costs. The owner prices it; anyone else can buy
  // it: a payment of ORN from their wallet straight to the owner, then the Market moves it.
  let { collection, name, title, n, row, buy, client, viewer, tip, pay: phone, reload, onshare, onhistory, }: {
    collection: string; name: string; title: string; n: number; row?: CollectableRow; buy?: CollectableRow; client?: CommunityClient; viewer?: number | null;
    tip?: Tip; pay?: Pay; onshare?: () => void; onhistory: () => void; reload: () => Promise<void>;
  } = $props();

  const { t, format } = display();
  let price = $state('');
  let busy = $state(false);
  let message = $state('');
  let buying = $state(false);
  let stage = $state<'review' | 'sending' | 'done' | 'unknown'>('review');
  let order = $state.raw<TipReview>();
  let payTo = $state('');
  let problem = $state('');
  // On a phone the 1.x app pays (see ./pay.ts): the review has no fee line and may ask for the password.
  let amount = $state('');
  let secret = $state('');
  const wallet = $derived(tip?.());
  const signedIn = $derived(!!client && !!viewer);

  async function run<T>(work: () => Promise<T>, fail: string): Promise<T | undefined> {
    busy = true; message = '';
    try { return await work(); }
    catch (e) { message = e === 'locked' ? t('Unlock your wallet to continue.') : typeof e === 'string' && e !== 'refused' ? e : fail; }
    finally { busy = false; }
  }

  async function setPrice(orn: number | null) {
    if (!client || !viewer || !row?.mine || row.held) return;
    const units = orn;
    const done = await run(() => client.request(viewer, { kind: 'collectable_price', collection, n, orn: units }),
      t('Couldn’t save that price. Check that you have a verified wallet, and try again.'));
    if (done) price = '';
    // A buyer may have reserved the piece since the seller opened it.
    await reload();
    if (row?.held) message = '';
  }
  function putOnSale() {
    const units = fromOrn(price);
    if (units === undefined) { message = t('Enter a price like 5 or 0.25.'); return; }
    void setPrice(units);
  }

  let hold = $state<{ pay_to: string; price: number; until: number }>();
  let pending = $state.raw<Purchase>();
  let blocked = $state(false);
  function journal() { return checkout(viewer!, collection, n, localStorage); }

  $effect(() => {
    if (!viewer || !row) return;
    try {
      const book = journal();
      const saved = book.read();
      if (row.mine && saved) book.clear(saved);
      pending = row.mine ? undefined : saved;
    } catch { blocked = true; }
  });

  // Only an explicit Buy click on a shared card can start a review. If the
  // listing changed, leave the fresh details open for another decision.
  let checked = false;
  $effect(() => {
    if (!buy || !row || checked) return;
    checked = true;
    const listed = priceUnits(row.price);
    if (!row.mine && !row.held && listed !== undefined && row.n === buy.n && row.owner === buy.owner && listed === priceUnits(buy.price)) {
      untrack(() => void startBuying());
    }
  });

  function uncertain() {
    stage = 'unknown';
    problem = t('Payment unconfirmed. Do not pay again. Check the original payment.');
  }

  async function startBuying() {
    if (busy || buying || blocked || !client || !viewer || !(wallet || phone)) return;
    problem = ''; order = undefined; stage = 'review'; secret = ''; message = '';
    busy = true;
    try {
      // Reread before every checkout, even after leaving or reopening the viewer.
      pending = journal().read();
      if (pending) {
        buying = true; stage = 'sending';
        const saved = pending;
        try {
          if (await settled(saved, wallet?.explore ?? phone?.explore)) {
            await claim(saved);
            return;
          }
        } catch { /* Keep the original reference for a later check. */ }
        uncertain();
        return;
      }
      // A cancelled review can reuse its original, unexpired reservation.
      if (!hold || hold.until * 1000 <= Date.now()) {
        const held = await client.request(viewer, { kind: 'collectable_hold', collection, n });
        const units = priceUnits(held?.price);
        if (!held?.pay_to || units === undefined) throw 'refused';
        hold = { pay_to: held.pay_to, price: units, until: held.until };
      }
      payTo = hold.pay_to; amount = toOrn(hold.price);
      if (wallet) order = await reviewTip(wallet, payTo, amount);
      buying = true;
    } catch (e) {
      message = typeof e === 'string' && e !== 'refused' ? e : t('This one can’t be bought right now.');
    } finally { busy = false; }
  }

  // Only retry delivery of the original receipt. Never call Send from here.
  async function claim(p: Purchase) {
    if (!client || !viewer) { uncertain(); return; }
    const book = journal();
    for (let i = 0; i < 12; i++) {
      try {
        await client.request(viewer, { kind: 'collectable_buy', collection, n, from: p.from, seq: p.seq });
      } catch (e) {
        if (i === 11 || (e !== 'refused' && e !== 'unavailable' && !/isn.t settled on the network yet/i.test(String(e)))) break;
        await new Promise(done => setTimeout(done, 5000));
        continue;
      }
      stage = 'done'; hold = undefined;
      try { book.clear(p); pending = undefined; } catch { blocked = true; }
      await reload();
      return;
    }
    uncertain();
  }

  async function pay() {
    const account = wallet, review = order, reservation = hold;
    if (stage !== 'review' || !buying || !client || !viewer || !reservation || pending || blocked) return;
    if (account ? !review || !current(account, review, payTo) : !phone || (phone.password() && !secret)) return;
    stage = 'sending'; problem = '';
    let submitted = false;
    try {
      const expected: Receipt = account && review
        ? { from: review.owner, seq: Number(review.review.sequence) }
        : await phone!.prepare();
      const book = journal();
      const p = { ...expected, to: payTo, units: reservation.price, until: reservation.until, confirmed: false };
      if (Date.now() >= p.until * 1000) {
        stage = 'unknown'; problem = t('Your hold expired. Check the price again.'); return;
      }
      book.begin(p);
      pending = p;
      submitted = true;
      const receipt = account && review
        ? confirmed(review, await account.payments.submit(review.owner, review.review))
        : await phone!.send(payTo, amount, phone!.password() ? secret : null, expected);
      book.confirm(p, receipt);
      pending = { ...p, confirmed: true };
      await claim(pending);
    } catch (e) {
      // Only explicit pre-signing failures can reopen a review. Transport
      // errors, interrupted approvals and missing replies may hide a debit.
      const refused = ['Payment approval cancelled.', 'Approval cancelled.', 'Cancelled.', 'password: wrong', 'password: needed',
        'Insufficient funds for this purchase.', 'The selected wallet changed.'];
      if (submitted && pending && refused.includes(String(e))) {
        try { journal().clear(pending); pending = undefined; submitted = false; } catch { blocked = true; }
      }
      if (submitted) { uncertain(); return; }
      stage = 'review';
      problem = e === 'Insufficient funds for this purchase.' ? t('Insufficient funds for this purchase.')
        : t('Couldn’t start payment. Check your wallet and approval.');
    } finally { secret = ''; }
  }

  const close = () => { if (stage !== 'sending') { buying = false; order = undefined; void reload(); } };
</script>

<div class="cb-details">
  <div class="cb-head">
    <div class="cb-title">
      <span class="cb-kicker">{name} · #{String(n).padStart(2, '0')}</span>
      <strong>{title}</strong>
    </div>
    {#if row}
      <div class="cb-cost">
        {#if row.price}
          <span class="cb-kicker">{t('Price')}</span>
          <strong class="cb-amount">{toOrn(row.price)} <small>ORN</small></strong>
        {:else}
          <span class="cb-kicker">{t('Status')}</span>
          <strong class="cb-off">{t('Not for sale')}</strong>
        {/if}
      </div>
    {/if}
  </div>
  {#if row}
    <div class="cb-row">
      <div class="cb-owner">
        <span class="cb-dot" class:cb-mine={row.mine}></span>
        {#if row.mine}<span>{t('You own this')}</span>{:else if row.owner}<span>{format('Owned by {0}', row.owner)}</span>{/if}
        <button type="button" class="piece-action" aria-label={t('Sale history')} title={t('Sale history')} onclick={onhistory}><History size={16}/></button>
        {#if signedIn && onshare}
          <button type="button" class="piece-action" aria-label={t('Share')} title={t('Share')} onclick={onshare}><Share size={16}/></button>
        {/if}
      </div>
      {#if signedIn}
        {#if row.mine && row.held}
          <p class="cb-fine" role="status">{t('Someone is buying this')}</p>
        {:else if row.mine}
          <div class="cb-sell">
            <label class="cb-field">
              <input inputmode="decimal" placeholder={t('Price in ORN')} bind:value={price} disabled={busy} onkeydown={e => { if (e.key === 'Enter') putOnSale(); }}/>
            </label>
            <button class="action primary" disabled={busy || !price.trim()} onclick={putOnSale}>{row.price ? t('Change price') : t('Put up for sale')}</button>
            {#if row.price}<button class="action" disabled={busy} onclick={() => setPrice(null)}>{t('Take off sale')}</button>{/if}
          </div>
        {:else if blocked}
          <p class="cb-alert" role="alert">{t('Check Activity and any pending payments in Send before trying again.')}</p>
        {:else if pending}
          <button class="action primary cb-buy" disabled={busy || buying} onclick={startBuying}>{t('Check payment')}</button>
        {:else if row.price && portal}
          <p class="cb-fine">{format('{0} ORN', toOrn(row.price))} · {t('Open Orien Wallet to buy this.')}</p>
        {:else if row.price}
          <button class="action primary cb-buy" disabled={busy || buying || row.held || !(wallet || phone)} onclick={startBuying}>
            {row.held ? t('Someone is buying this') : format('Buy for {0} ORN', toOrn(row.price))}
          </button>
        {/if}
      {/if}
    </div>
    {#if !signedIn}<p class="cb-fine">{t('Sign in to buy or sell.')}</p>{/if}
    {#if message}<p class="cb-alert" role="alert">{message}</p>{/if}
  {/if}
</div>

{#if buying}
  <Modal z={40} title={stage === 'done' ? t('It’s yours') : format('Buy {0}', title)}
    subtitle={stage === 'review' ? t('Check the details, then confirm.') : undefined} {close} busy={stage === 'sending'}
    submit={stage === 'review' ? pay : undefined}>
    {#if stage === 'done'}
      <p class="cb-alert">{format('The payment settled and {0} is now yours.', title)}</p>
    {:else if stage === 'unknown'}
      <p class="cb-alert" role="alert">{problem}</p>
    {:else}
      <Party role={t('To')} name={row?.owner ?? t('Owner')} address={payTo}/>
      <dl>
        <div><dt>{t('Price')}</dt><dd>{amount} ORN</dd></div>
        {#if order}
          <div><dt>{t('Network fee')}</dt><dd>{order.review.fee} ORN</dd></div>
          <div class="cb-total"><dt>{t('Total')}</dt><dd>{order.total} ORN</dd></div>
        {/if}
      </dl>
      {#if wallet && unavailable(wallet, payTo)}<p class="cb-alert" role="alert">{unavailable(wallet, payTo)}</p>{/if}
      {#if !wallet && phone?.password()}
        <label class="cb-secret"><span>{t('Wallet password')}</span><input type="password" autocomplete="current-password" bind:value={secret} disabled={stage === 'sending'}/></label>
      {/if}
      {#if problem && stage === 'review'}<p class="cb-alert" role="alert">{problem}</p>{/if}
      <p class="cb-fine">{t('Held for you for 15 minutes. This payment can’t be reversed.')}</p>
      {#if stage === 'sending'}<p class="cb-status" role="status">{t('Paying and waiting for the network. Don’t pay again.')}</p>{/if}
    {/if}
    {#snippet footer()}
      {#if stage === 'review'}
        <button class="action primary" disabled={!wallet && !!phone?.password() && !secret} onclick={pay}>{format('Buy for {0} ORN', amount)}</button>
        <button class="action" onclick={close}>{t('Cancel')}</button>
      {:else if stage !== 'sending'}
        <button class="action primary" onclick={close}>{t('Close')}</button>
      {/if}
    {/snippet}
  </Modal>
{/if}

<style>
  .cb-details { display: grid; grid-template-columns: minmax(0, 1fr); gap: 14px; padding: 18px 22px 22px; }
  .cb-head { display: flex; justify-content: space-between; align-items: flex-end; gap: 16px; }
  .cb-title, .cb-cost { display: grid; gap: 2px; }
  .cb-cost { text-align: right; }
  .cb-kicker { color: var(--dim); font-size: 11.5px; font-weight: 600; letter-spacing: .06em; text-transform: uppercase; }
  .cb-title strong { font-size: 30px; font-weight: 620; letter-spacing: -.03em; line-height: 1.1; font-variant-numeric: tabular-nums; }
  .cb-amount { font-size: 30px; font-weight: 620; letter-spacing: -.03em; line-height: 1.1; font-variant-numeric: tabular-nums; }
  .cb-amount small { font-size: 14px; font-weight: 600; color: var(--dim); letter-spacing: 0; }
  .cb-off { font-size: 17px; font-weight: 540; color: var(--dim); line-height: 1.6; }
  .cb-owner { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; color: var(--dim); font-size: 13.5px; }
  .piece-action { display: inline-grid; place-items: center; width: 36px; height: 36px; padding: 0; background: transparent; border: 1px solid var(--stroke); border-radius: 9px; color: var(--ink); }
  .piece-action:hover { background: var(--surface-hover); }
  @media (pointer: coarse) { .piece-action { width: 44px; height: 44px; } }
  .cb-dot { width: 8px; height: 8px; border-radius: 50%; background: var(--dim); opacity: .5; }
  .cb-dot.cb-mine { background: var(--accent); opacity: 1; box-shadow: 0 0 10px var(--accent); }
  .cb-details :global(button), .cb-details :global(input) { font-family: inherit; }
  .cb-row { display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
  .cb-sell { display: flex; gap: 10px; align-items: center; min-width: 0; }
  .cb-field { height: 44px; box-sizing: border-box; flex: 0 1 190px; width: 190px; min-width: 0; display: flex; align-items: center; border-radius: 12px; border: 1px solid var(--stroke); background: color-mix(in srgb, var(--ink) 6%, transparent); padding: 0 14px; transition: border-color .15s ease; }
  .cb-field:focus-within { border-color: var(--accent); }
  .cb-field input { flex: 1; min-width: 0; padding: 0; height: 100%; border: 0; outline: 0; background: transparent; color: var(--ink); font: inherit; font-size: 15px; font-variant-numeric: tabular-nums; }
  /* Buttons look the same wherever a piece is opened, whatever the page around it styles. */
  .cb-details .action { color: var(--ink); background: none; border: 1px solid var(--stroke); }
  .cb-details .action:enabled:hover { background: var(--surface); }
  .cb-details .action.primary { color: var(--background); background: var(--ink); border-color: transparent; }
  .cb-details .action.primary:enabled:hover { background: var(--accent); }
  .cb-details .action:disabled { opacity: .45; }
  .cb-sell .action, .cb-buy { flex: none; height: 44px; box-sizing: border-box; padding: 0 20px; border-radius: 12px; white-space: nowrap; font-size: 14px; line-height: 1; }
  .cb-secret { display: grid; gap: 7px; color: var(--quiet, var(--dim)); font-size: 12.5px; }
  .cb-secret input { padding: 12px 14px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 12px; color: var(--ink); font: inherit; font-size: 15px; outline: none; }
  .cb-alert, .cb-status { padding: 11px 14px; border-radius: 12px; background: var(--surface); border: 1px solid var(--stroke); line-height: 1.5; color: var(--ink); margin: 0; }
  .cb-fine { color: var(--dim); font-size: 12.5px; line-height: 1.55; margin: 0; }
  dl { display: grid; margin: 0; border-radius: 14px; background: var(--surface); border: 1px solid var(--divider); padding: 4px 16px; }
  dl div { display: flex; justify-content: space-between; gap: 14px; padding: 10px 0; border-bottom: 1px solid var(--divider); }
  dl div:last-child { border-bottom: 0; }
  dt { color: var(--dim); }
  dd { margin: 0; font-variant-numeric: tabular-nums; text-align: right; }
  .cb-total dt, .cb-total dd { color: var(--ink); font-weight: 620; }
  /* A narrow screen: the price box and its button share the full row. */
  @media (max-width: 600px) {
    .cb-details { padding: 18px 18px 22px; }
    .cb-sell { flex: 1 1 100%; display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
    .cb-field { grid-column: 1 / -1; width: auto; height: 50px; }
    .cb-sell .action { height: 48px; width: 100%; }
    .cb-sell .action:only-of-type { grid-column: 1 / -1; }
    .cb-buy { flex: 1 1 100%; height: 50px; }
  }
</style>
