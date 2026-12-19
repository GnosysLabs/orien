<script lang="ts">
  import Avatar from '../messages/Avatar.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import Modal from '../../components/Modal.svelte';
  import Party from '../../components/Party.svelte';
  import Amount from '../../components/Amount.svelte';
  import { ornText } from '../../components/format.ts';
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { feed, type Dialog } from './feed.svelte.ts';
  import { confirmed, current, reviewTip, unavailable, type TipReview } from './tips.ts';

  let { dialog }: { dialog: Extract<Dialog, { kind: 'tip' }> } = $props();
  const { t, settings } = display();
  const f = feed();
  const target = untrack(() => dialog);
  const { name, to, post } = target;
  const changed = $derived(!!post && post.author?.tip_to !== to);
  const pending = $derived(!!f.pending.dialog);
  const preview = f.client.offline && f.client.simulateTip;
  const wallet = $derived(f.actions.tip?.());
  // Payments are off while balances are hidden; say so instead of failing.
  const blocked = $derived(wallet && (settings.hidden ? 'Show your balance to send a tip.' : unavailable(wallet, to)));
  let amount = $state('5');
  const valid = $derived(/^\d{1,11}(\.\d{1,9})?$/.test(amount.trim()) && Number(amount) > 0);
  let order = $state.raw<TipReview>();
  let error = $state('');
  let checkActivity = $state(false);
  const close = () => { if (!pending) f.dialog = undefined; };
  const stage = $derived(checkActivity ? 'unknown' : (!preview && wallet && blocked) ? 'blocked' : order && wallet ? 'review' : 'amount');
  const subtitle = $derived(stage === 'review' ? 'Check the details, then confirm.' : stage === 'amount' ? (preview ? 'Preview only. No ORN will move.' : 'Say thanks with ORN.') : undefined);
  const stale = $derived(!!order && !!wallet && (!current(wallet, order, to) || changed));
  const typed = $derived(amount.trim());
  const issue = $derived(typed && !valid ? 'Enter an amount like 5 or 0.25. Up to 9 decimals.' : '');

  async function attribute(receipt: { from: string; seq: number }) {
    // Only retry attribution while the ledger index catches up. Never retry
    // the payment or attach it to another user's post after a session change.
    if (!post) return;
    const id = post.id;
    const viewer = f.you?.id;
    for (let i = 0; i < 12 && f.you?.id === viewer; i++) {
      try {
        const tips = await f.call({kind:'tip', id, ...receipt});
        if (typeof tips.count === 'number') { f.patch(id, { tips }); return; }
      } catch (e) {
        if (e === 'locked' || viewer !== f.you?.id) return;
        if (e !== 'refused' && e !== 'unavailable') break;
      }
      await new Promise(done => setTimeout(done, 5000));
    }
    f.toast('Tip sent. Its post total hasn’t updated yet.');
  }

  function review() {
    if (!valid || pending || order || checkActivity || (!preview && blocked)) return;
    error = '';
    void f.run('dialog', async () => {
      if (preview) {
        const receipt = await preview(amount.trim());
        f.dialog = undefined;
        f.toast('Preview tip recorded.');
        void attribute(receipt);
      } else if (wallet) {
        try { order = await reviewTip(wallet, to, amount.trim()); }
        catch (e) { error = e === 'locked' ? 'Unlock your wallet to continue.' : typeof e === 'string' ? e : 'Fee unavailable. Please try again.'; }
      }
    });
  }

  function confirm() {
    const payment = order;
    const account = wallet;
    if (pending || !account || !payment || checkActivity || blocked
      || !current(account, payment, to) || changed) return;
    error = '';
    void f.run('dialog', async () => {
      try {
        const receipt = await account.payments.submit(payment.owner, payment.review);
        const reference = confirmed(payment, receipt);
        if (f.dialog !== target) return;
        f.dialog = undefined;
        f.toast(receipt.warning || 'Tip sent.');
        void attribute(reference);
      } catch (e) {
        checkActivity = true;
        error = typeof e === 'string' ? e : 'Result unknown. Check Activity before sending again.';
      } finally { f.client.refreshAfterTip?.(); }
    });
  }
</script>


{#snippet recipient()}
  <Party role="To" {name} address={to}>
    {#snippet avatar()}<Avatar name={name} file={post?.author?.picture ?? target.picture} look={lookOf(post?.author ?? name)} load={f.picture} size={46}/>{/snippet}
  </Party>
{/snippet}

{#snippet foot()}
  {#if stage === 'unknown'}
    <button class="action primary" onclick={close}>Close</button>
  {:else if stage === 'blocked' || stale}
    <button class="action primary" onclick={close}>Close</button>
  {:else if stage === 'review'}
    {#if !pending && order}
      <button class="action primary" onclick={confirm}>{t('Tip')} {order.review.amount} ORN</button>
      <button class="action" onclick={() => { order = undefined; error = ''; }}>{t('Edit')}</button>
    {/if}
  {:else if preview || wallet}
    <button class="action primary" disabled={pending || !valid} onclick={review}>{preview ? 'Simulate tip' : 'Review tip'}</button>
    <button class="action" disabled={pending} onclick={close}>{t('Cancel')}</button>
  {:else}
    <button class="action primary" onclick={close}>Close</button>
  {/if}
{/snippet}

<Modal title={stage === 'review' ? 'Review tip' : 'Send a tip'} {subtitle} {close} busy={pending} submit={stage === 'amount' ? review : stage === 'review' ? confirm : undefined} footer={foot}>
  {@render recipient()}
  {#if error}<p class="alert" role="alert">{error}</p>{/if}
  {#if checkActivity}
    <p class="alert">Check Activity and any pending payments in Send before trying again.</p>
  {:else if preview || wallet}
    {#if !preview && blocked}
      <p class="alert" role="alert">{blocked}</p>
    {:else if order && wallet}
      {#if stale}
        <p class="alert" role="alert">Wallet details changed. Close and review the tip again.</p>
      {:else}
        <div class="hero"><strong>{ornText(order.review.amount)}</strong><span>ORN</span></div>
        <dl>
          <div><dt>Amount</dt><dd>{order.review.amount} ORN</dd></div>
          <div><dt>Network fee</dt><dd>{order.review.fee} ORN</dd></div>
          <div class="total"><dt>{t('Total')}</dt><dd>{order.total} ORN</dd></div>
        </dl>
        <p class="fine">Check the full address. This payment can’t be reversed. The author will know who tipped them.</p>
        {#if pending}<p class="status" role="status">Waiting for confirmation. Don’t send this payment again.</p>{/if}
      {/if}
    {:else}
      <Amount bind:value={amount} presets={['1', '5', '10']} disabled={pending} invalid={!!issue} label="Custom amount"
        note={issue || (preview ? undefined : 'You’ll see the fee before anything is sent.')}/>
    {/if}
    {#if !preview && wallet && stage !== 'unknown'}
      <Party compact role={t('From')} name={wallet.name || t('Wallet')} address={wallet.owner}
        detail={!settings.hidden && wallet.balance ? ornText(wallet.balance) + ' ORN ' + t('Available balance').toLowerCase() : undefined}/>
      {#if wallet.state.notice}<p class="fine">{wallet.state.notice}</p>{/if}
    {/if}
  {:else}
    <p class="fine">Sending ORN isn’t available in this build.</p>
  {/if}
</Modal>

<style>
  .alert, .status { padding: 11px 14px; border-radius: 12px; background: var(--surface); border: 1px solid var(--stroke); line-height: 1.5; color: var(--ink); }
  .fine { color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  .hero { display: flex; align-items: baseline; justify-content: center; gap: 9px; padding: 10px 0 2px; }
  .hero strong { font-size: 46px; font-weight: 600; letter-spacing: -.04em; line-height: 1.1; font-variant-numeric: tabular-nums; }
  .hero span { color: var(--dim); font-size: 15px; font-weight: 600; }
  dl { display: grid; margin: 0; border-radius: 14px; background: var(--surface); border: 1px solid var(--divider); padding: 4px 16px; }
  dl div { display: flex; justify-content: space-between; gap: 14px; padding: 10px 0; border-bottom: 1px solid var(--divider); }
  dl div:last-child { border-bottom: 0; }
  dt { color: var(--dim); }
  dd { margin: 0; font-variant-numeric: tabular-nums; text-align: right; }
  .total dt, .total dd { color: var(--ink); font-weight: 620; }
</style>
