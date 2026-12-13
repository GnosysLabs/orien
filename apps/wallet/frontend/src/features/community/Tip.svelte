<script lang="ts">
  import AddressText from '../activity/AddressText.svelte';
  import UserLabel from '../messages/UserLabel.svelte';
  import { untrack } from 'svelte';
  import CopyButton from '../../components/CopyButton.svelte';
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
  const blocked = $derived(wallet && unavailable(wallet, to));
  let amount = $state('5');
  const valid = $derived(/^\d{1,11}(\.\d{1,9})?$/.test(amount.trim()) && Number(amount) > 0);
  let order = $state.raw<TipReview>();
  let manual = $state(false);
  let password = $state('');
  const typed = $derived(manual || wallet?.state.approval === 'password');
  let error = $state('');
  let checkActivity = $state(false);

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
    if (!valid || pending || order || checkActivity) return;
    error = '';
    void f.run('dialog', async () => {
      if (preview) {
        const receipt = await preview(amount.trim());
        f.dialog = undefined;
        f.toast('Preview tip recorded.');
        void attribute(receipt);
      } else if (wallet) {
        try { order = await reviewTip(wallet, to, amount.trim()); }
        catch (e) { error = typeof e === 'string' ? e : 'Fee unavailable. Please try again.'; }
      }
    });
  }

  function confirm() {
    const payment = order;
    const account = wallet;
    if (pending || !account || !payment || checkActivity || (typed && !password)
      || !current(account, payment, to) || changed) return;
    error = '';
    void f.run('dialog', async () => {
      try {
        const task = account.payments.submit(payment.owner, payment.review, typed ? password : null, false);
        password = '';
        const receipt = await task;
        const reference = confirmed(payment, receipt);
        if (f.dialog !== target) return;
        f.dialog = undefined;
        f.toast(receipt.warning || 'Tip sent.');
        void attribute(reference);
      } catch (e) {
        password = '';
        if (e === 'password: needed' || e === 'password: wrong') {
          manual = true;
          error = e === 'password: wrong' ? 'Incorrect wallet password.' : 'Enter your wallet password to continue.';
          return;
        }
        checkActivity = true;
        error = typeof e === 'string' ? e : 'Result unknown. Check Activity before sending again.';
      } finally { f.client.refreshAfterTip?.(); }
    });
  }
</script>

<p>{t('Tip')} <UserLabel person={{ name, picture: post?.author?.picture ?? target.picture }} load={f.picture} size={30}/></p>
<div class="line muted">
  <div class="grow"><AddressText address={to}/></div>
  <CopyButton text={to} label={t('Copy address')}/>
</div>
{#if error}<p role="alert">{error}</p>{/if}
{#if checkActivity}
  <p>Check Activity and any pending payments in Send before trying again.</p>
{:else if preview || wallet}
  {#if !preview && wallet}
    <p>{t('From')} · {wallet.name || t('Wallet')}</p>
    <AddressText address={wallet.owner}/>
    {#if !settings.hidden && wallet.balance}<p>{t('Available balance')} · {wallet.balance} ORN</p>{/if}
    {#if wallet.state.notice}<p>{wallet.state.notice}</p>{/if}
  {/if}
  {#if !preview && blocked}
    <p role="alert">{blocked}</p>
  {:else if order && wallet}
    {#if !current(wallet, order, to) || changed}
      <p role="alert">Wallet details changed. Close and review the tip again.</p>
    {:else}
      <p>{order.review.amount} ORN + {order.review.fee} ORN fee</p>
      <strong>{t('Total')} · {order.total} ORN</strong>
      <p>Check the full address. This payment can’t be reversed. The author will know who tipped them.</p>
      {#if typed}
        <label>Wallet password<input class="field" type="password" disabled={pending} autocomplete="off" bind:value={password}/></label>
      {:else if wallet.state.approval === 'touch'}
        <button class="link" disabled={pending} onclick={() => manual = true}>Use wallet password</button>
      {/if}
      {#if pending}
        <p role="status">Waiting for confirmation. Don’t send this payment again.</p>
      {:else}
        <div class="line preset">
          <button class="action primary" disabled={typed && !password} onclick={confirm}>{t('Tip')} {order.review.amount} ORN</button>
          <button class="action" onclick={() => { order = undefined; password = error = ''; }}>{t('Edit')}</button>
        </div>
      {/if}
    {/if}
  {:else}
    <div class="line preset">
      {#each ['1','5','10'] as value}
        <button class="action" aria-pressed={amount === value} disabled={pending} onclick={() => amount = value}>{value} ORN</button>
      {/each}
    </div>
    <input class="field" bind:value={amount} disabled={pending} aria-label="Custom amount" inputmode="decimal"/>
    <p class="muted">{preview ? 'Preview only. No ORN will move.' : 'Review the recipient, amount and fee before you confirm.'}</p>
    <button class="action primary" disabled={pending || !valid} onclick={review}>{preview ? 'Simulate tip' : 'Review tip'}</button>
  {/if}
{:else}
  <p class="muted">Open Wallet 1.x to send a tip. This build has no payment signer.</p>
{/if}

<style>
  p { margin: 10px 0; line-height: 1.5; }
  .preset { margin: 15px 0 10px; }
  .preset [aria-pressed=true] { background: var(--selected); color: var(--accent); }
</style>
