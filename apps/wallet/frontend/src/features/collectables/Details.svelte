<script lang="ts">
  import Modal from '../../components/Modal.svelte';
  import Party from '../../components/Party.svelte';
  import { ornText } from '../../components/format.ts';
  import type { CollectableRow, CommunityClient } from '../../services/community.ts';
  import { confirmed, current, reviewTip, unavailable, type Tip, type TipReview } from '../community/tips.ts';
  import { fromOrn, toOrn } from './collections.ts';

  // Who owns one collectable and what it costs. The owner prices it; anyone else can buy
  // it: a payment of ORN from their wallet straight to the owner, then the Market moves it.
  let { collection, name, title, n, row, client, viewer, tip, reload, }: {
    collection: string; name: string; title: string; n: number; row?: CollectableRow; client?: CommunityClient; viewer?: number | null;
    tip?: Tip; reload: () => Promise<void>;
  } = $props();

  let price = $state('');
  let busy = $state(false);
  let message = $state('');
  let buying = $state(false);
  let stage = $state<'review' | 'sending' | 'done' | 'unknown'>('review');
  let order = $state.raw<TipReview>();
  let payTo = $state('');
  let problem = $state('');
  const wallet = $derived(tip?.());
  const signedIn = $derived(!!client && !!viewer);

  async function run<T>(work: () => Promise<T>, fail: string): Promise<T | undefined> {
    busy = true; message = '';
    try { return await work(); }
    catch (e) { message = e === 'locked' ? 'Unlock your wallet to continue.' : typeof e === 'string' && e !== 'refused' ? e : fail; }
    finally { busy = false; }
  }

  async function setPrice(orn: number | null) {
    if (!client || !viewer) return;
    const units = orn;
    const done = await run(() => client.request(viewer, { kind: 'collectable_price', collection, n, orn: units }),
      'Couldn’t save that price. Check that you have a verified wallet, and try again.');
    if (done) { price = ''; await reload(); }
  }
  async function feature(on: boolean) {
    if (!client || !viewer) return;
    const done = await run(() => client.request(viewer, { kind: 'collectable_feature', collection: on ? collection : null, n: on ? n : null }),
      'Couldn’t change your profile. Try again.');
    if (done) await reload();
  }
  function putOnSale() {
    const units = fromOrn(price);
    if (units === undefined) { message = 'Enter a price like 5 or 0.25.'; return; }
    void setPrice(units);
  }

  async function startBuying() {
    if (!client || !viewer || !wallet) return;
    problem = ''; order = undefined; stage = 'review';
    const held = await run(() => client.request(viewer, { kind: 'collectable_hold', collection, n }),
      'This one can’t be bought right now.');
    if (!held?.pay_to) return;
    payTo = held.pay_to;
    try { order = await reviewTip(wallet, held.pay_to, toOrn(held.price)); buying = true; }
    catch (e) { message = typeof e === 'string' ? e : 'Fee unavailable. Please try again.'; }
  }

  async function pay() {
    const account = wallet, review = order;
    if (!client || !viewer || !account || !review || !current(account, review, payTo)) return;
    stage = 'sending'; problem = '';
    let receipt: { from: string; seq: number };
    try { receipt = confirmed(review, await account.payments.submit(review.owner, review.review)); }
    catch (e) {
      stage = 'unknown';
      problem = typeof e === 'string' ? e : 'Result unknown. Check Activity before paying again.';
      return;
    }
    // The payment is made. Only claiming it is retried, while the network catches up.
    for (let i = 0; i < 12; i++) {
      try {
        await client.request(viewer, { kind: 'collectable_buy', collection, n, ...receipt });
        stage = 'done'; await reload(); return;
      } catch (e) {
        if (e !== 'refused' && e !== 'unavailable') break;
      }
      await new Promise(done => setTimeout(done, 5000));
    }
    stage = 'unknown';
    problem = 'Your payment went through, but this collectable hasn’t moved to you yet. Don’t pay again: check back in a few minutes.';
  }

  const close = () => { if (stage !== 'sending') { buying = false; order = undefined; void reload(); } };
</script>

<div class="details">
  <div class="head">
    <div class="title">
      <span class="kicker">{name} · #{String(n).padStart(2, '0')}</span>
      <strong>{title}</strong>
    </div>
    {#if row}
      <div class="cost">
        {#if row.price}
          <span class="kicker">Price</span>
          <strong class="amount">{toOrn(row.price)} <small>ORN</small></strong>
        {:else}
          <span class="kicker">Status</span>
          <strong class="off">Not for sale</strong>
        {/if}
      </div>
    {/if}
  </div>
  {#if row}
    <div class="row">
      <div class="owner">
        <span class="dot" class:mine={row.mine}></span>
        {#if row.mine}<span>You own this</span>{:else if row.owner}<span>Owned by <b>{row.owner}</b></span>{/if}
      </div>
      {#if signedIn}
        {#if row.mine}
          <div class="sell">
            <label class="field">
              <input inputmode="decimal" placeholder="Price in ORN" bind:value={price} disabled={busy} onkeydown={e => { if (e.key === 'Enter') putOnSale(); }}/>
            </label>
            <button class="action primary" disabled={busy || !price.trim()} onclick={putOnSale}>{row.price ? 'Change price' : 'Put up for sale'}</button>
            {#if row.price}<button class="action" disabled={busy} onclick={() => setPrice(null)}>Take off sale</button>{/if}
          </div>
        {:else if row.price}
          <button class="action primary buy" disabled={busy || row.held || !wallet} onclick={startBuying}>
            {row.held ? 'Someone is buying this' : 'Buy for ' + toOrn(row.price) + ' ORN'}
          </button>
        {/if}
      {/if}
    </div>
    {#if signedIn && row.mine}
      <button class="action wide" disabled={busy} onclick={() => feature(!row.featured)}>{row.featured ? 'Remove from my profile' : 'Feature on my profile'}</button>
    {/if}
    {#if !signedIn}<p class="fine">Sign in to buy or sell.</p>{/if}
    {#if message}<p class="alert" role="alert">{message}</p>{/if}
  {/if}
</div>

{#if buying && order && wallet}
  <Modal title={stage === 'done' ? 'It’s yours' : 'Buy ' + title}
    subtitle={stage === 'review' ? 'Check the details, then confirm.' : undefined} {close} busy={stage === 'sending'}
    submit={stage === 'review' ? pay : undefined}>
    {#if stage === 'done'}
      <p class="alert">The payment settled and {title} is now yours.</p>
    {:else if stage === 'unknown'}
      <p class="alert" role="alert">{problem}</p>
    {:else}
      <Party role="To" name={row?.owner ?? 'Owner'} address={payTo}/>
      <dl>
        <div><dt>Price</dt><dd>{order.review.amount} ORN</dd></div>
        <div><dt>Network fee</dt><dd>{order.review.fee} ORN</dd></div>
        <div class="total"><dt>Total</dt><dd>{order.total} ORN</dd></div>
      </dl>
      {#if unavailable(wallet, payTo)}<p class="alert" role="alert">{unavailable(wallet, payTo)}</p>{/if}
      <p class="fine">Held for you for 15 minutes. This payment can’t be reversed. Your balance: {wallet.balance ? ornText(wallet.balance) : '–'} ORN.</p>
      {#if stage === 'sending'}<p class="status" role="status">Paying and waiting for the network. Don’t pay again.</p>{/if}
    {/if}
    {#snippet footer()}
      {#if stage === 'review'}
        <button class="action primary" onclick={pay}>Buy for {order!.review.amount} ORN</button>
        <button class="action" onclick={close}>Cancel</button>
      {:else if stage !== 'sending'}
        <button class="action primary" onclick={close}>Close</button>
      {/if}
    {/snippet}
  </Modal>
{/if}

<style>
  .details { display: grid; gap: 14px; padding: 18px 22px 22px; }
  .head { display: flex; justify-content: space-between; align-items: flex-end; gap: 16px; }
  .title, .cost { display: grid; gap: 2px; }
  .cost { text-align: right; }
  .kicker { color: var(--dim); font-size: 11.5px; font-weight: 600; letter-spacing: .06em; text-transform: uppercase; }
  .title strong { font-size: 30px; font-weight: 620; letter-spacing: -.03em; line-height: 1.1; font-variant-numeric: tabular-nums; }
  .amount { font-size: 30px; font-weight: 620; letter-spacing: -.03em; line-height: 1.1; font-variant-numeric: tabular-nums; }
  .amount small { font-size: 14px; font-weight: 600; color: var(--dim); letter-spacing: 0; }
  .off { font-size: 17px; font-weight: 540; color: var(--dim); line-height: 1.6; }
  .owner { display: flex; align-items: center; gap: 8px; color: var(--dim); font-size: 13.5px; }
  .owner b { color: var(--ink); font-weight: 580; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--dim); opacity: .5; }
  .dot.mine { background: var(--accent); opacity: 1; box-shadow: 0 0 10px var(--accent); }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
  .sell { display: flex; gap: 10px; align-items: center; }
  .field { height: 44px; box-sizing: border-box; width: 190px; min-width: 0; display: flex; align-items: center; border-radius: 12px; border: 1px solid var(--stroke); background: var(--bg, var(--surface)); padding: 0 14px; transition: border-color .15s ease; }
  .field:focus-within { border-color: var(--accent); }
  .field input { flex: 1; min-width: 0; padding: 0; height: 100%; border: 0; outline: 0; background: transparent; color: var(--ink); font: inherit; font-size: 15px; font-variant-numeric: tabular-nums; }
  .sell .action, .buy { height: 44px; box-sizing: border-box; padding: 0 20px; border-radius: 12px; }
  .alert, .status { padding: 11px 14px; border-radius: 12px; background: var(--surface); border: 1px solid var(--stroke); line-height: 1.5; color: var(--ink); margin: 0; }
  .fine { color: var(--dim); font-size: 12.5px; line-height: 1.55; margin: 0; }
  dl { display: grid; margin: 0; border-radius: 14px; background: var(--surface); border: 1px solid var(--divider); padding: 4px 16px; }
  dl div { display: flex; justify-content: space-between; gap: 14px; padding: 10px 0; border-bottom: 1px solid var(--divider); }
  dl div:last-child { border-bottom: 0; }
  dt { color: var(--dim); }
  dd { margin: 0; font-variant-numeric: tabular-nums; text-align: right; }
  .total dt, .total dd { color: var(--ink); font-weight: 620; }
</style>
