<script lang="ts">
  import { tick, untrack } from 'svelte';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import Check from '@lucide/svelte/icons/circle-check';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import Wallet from '@lucide/svelte/icons/wallet';
  import { display } from '../../preferences.svelte.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import { addressProblem, addressText, amountProblem, destinations, stillCurrent,
    type Payments, type PaymentState, type Quote, type Receipt, type Recipient, type Review } from '../../services/payments.ts';
  import RecipientField from './RecipientField.svelte';
  import CopyButton from '../../components/CopyButton.svelte';

  let { snapshot, paymentState, payments, recipient, showReceipt, refreshWallet, close, sending = $bindable() }: {
    snapshot: Snapshot; paymentState: PaymentState; payments: Payments; recipient: string; sending: boolean;
    showReceipt: (reference: string, address: string) => void;
    refreshWallet: () => Promise<void> | undefined; close: () => void;
  } = $props();

  const { t } = display();
  const id = $props.id();
  const owner = $derived(snapshot.overview.address);
  const balance = $derived(snapshot.overview.balance);
  const fromIcon = $derived(snapshot.wallets?.find(w => w.address === snapshot.overview.address)?.icon);
  const preview = $derived(paymentState.approval === 'preview');
  const book = $derived(destinations(snapshot));
  let selected = $state.raw<Recipient>();
  let text = $state(untrack(() => recipient));
  const address = $derived(addressText(text));
  let amount = $state('');
  let amountInput = $state<HTMLInputElement>();
  const value = $derived(amount.trim());
  const invalid = $derived(amountProblem(value));
  let quote = $state.raw<Quote>();
  let quoting = $state(false);
  let retry = $state(0);
  let quoteFailed = $state(false);
  let review = $state.raw<Review & { total: string; after?: string | null }>();
  let receipt = $state.raw<Receipt>();
  let issue = $state('');
  let password = $state('');
  let remember = $state(false);
  let manual = $state(false);
  let saving = $state(false);
  let savingName = $state(false);
  let contact = $state('');
  let saved = $state('');
  let refreshing = $state(false);
  const needsPassword = $derived(!preview && (paymentState.approval === 'password' || manual));
  const available = $derived(balance !== null && paymentState.most !== '0' && !!paymentState.most);
  const ready = $derived(available && !addressProblem(address, snapshot, book) && !invalid &&
    !quoting && quote?.amount && quote.fee && !quote.problem && !paymentState.blocked);

  $effect(() => {
    const amount = value;
    const funds = balance;
    retry;
    quote = undefined;
    quoteFailed = false;
    quoting = false;
    if (!amount || invalid || paymentState.pending || receipt || review) return;
    let current = true;
    quoting = true;
    void payments.quote(amount, funds).then(result => {
      if (current) quote = result;
    }).catch(() => { if (current) quoteFailed = true; })
      .finally(() => { if (current) quoting = false; });
    return () => { current = false; };
  });

  function edit() {
    review = undefined;
    password = issue = '';
    remember = manual = false;
  }

  function begin() {
    const pending = paymentState.pending;
    if (sending || refreshing || paymentState.blocked || review) return;
    if (pending) {
      review = { to: pending.to, amount: pending.amount, fee: pending.fee, resume: pending.digest,
        balance, sequence: paymentState.sequence, total: pending.total };
    } else if (ready && quote?.amount && quote.fee && quote.total) {
      review = { to: address, amount: quote.amount, fee: quote.fee, resume: null, balance,
        sequence: paymentState.sequence, total: quote.total, after: quote.after };
    }
    issue = '';
  }

  async function refresh() {
    refreshing = true;
    try { await refreshWallet(); }
    finally { refreshing = false; }
  }

  async function confirm() {
    if (sending || !review || paymentState.approval === 'unavailable' ||
        !stillCurrent(review, snapshot) || (needsPassword && !password)) return;
    sending = true;
    issue = '';
    const { total: _total, after: _after, ...request } = review;
    try {
      const task = payments.submit(owner, request, needsPassword ? password : null, needsPassword && remember);
      password = '';
      receipt = await task;
      edit();
    } catch (error) {
      password = '';
      if (error === 'password: needed' || error === 'password: wrong') {
        manual = true;
        issue = error === 'password: wrong' ? t("That is not this wallet's password.") : 'Enter your wallet password to continue.';
        return;
      }
      // Do not leave a one-click retry behind after a possible broadcast.
      edit();
      issue = typeof error === 'string' ? error : 'Result unknown. Check Activity before sending again.';
    } finally {
      sending = false;
    }
    await refresh();
    if (!receipt && !paymentState.pending && paymentState.sequence !== request.sequence) {
      text = amount = '';
      selected = undefined;
      issue = 'The order number has changed. Check Activity before making another payment.';
    }
  }

  async function save() {
    if (saving || !receipt || !contact.trim()) return;
    issue = '';
    saving = true;
    try {
      await payments.save(owner, receipt.to, contact.trim());
      saved = contact.trim();
      savingName = false;
      await refresh();
    } catch (error) { issue = typeof error === 'string' ? error : 'Could not save contact.'; }
    finally { saving = false; }
  }

  function focusAmount() { void tick().then(() => amountInput?.focus()); }
</script>

{#snippet destination(to: string)}
  {@const person = book.get(to) ?? (selected?.address === to ? selected : undefined)}
  <div class="destination">
    <div>
      <span>{t('To')}</span>
      {#if person || saved}<strong>{person?.name || saved}</strong>{/if}
      <code dir="ltr">{to}</code>
    </div>
    <CopyButton text={to} label={t('Copy address')}/>
  </div>
{/snippet}

{#snippet summary(amount: string, fee: string, total: string, after?: string | null)}
  <dl>
    <div><dt>{t('Amount')}</dt><dd>{amount} ORN</dd></div>
    <div><dt>{t('Network fee')}</dt><dd>{fee} ORN</dd></div>
    <div class="total"><dt>{t('Total')}</dt><dd>{total} ORN</dd></div>
    {#if after}<div><dt>{t('Balance after')}</dt><dd>{after} ORN</dd></div>{/if}
  </dl>
{/snippet}

<div class="send">
  {#if preview}<p class="preview">Preview only. No ORN will move.</p>{/if}
  <div class="line"><span>{t('From')}</span><strong>{#if fromIcon}<span aria-hidden="true">{fromIcon}</span>{:else}<Wallet size={14}/>{/if}{snapshot.walletName || t('Your wallet')}</strong></div>
  {#if !receipt}
    <div class="line"><span>{t('Available balance')}</span><strong>{balance ?? '—'} ORN</strong></div>
  {/if}

  {#if receipt}
    <h3 role="status"><Check size={22}/>{receipt.amount} ORN · {t('Sent')}</h3>
    <p>{t('Finalized')} · {receipt.seconds < 1 ? '< 1 s' : receipt.seconds.toFixed(1) + ' s'}</p>
    {@render destination(receipt.to)}
    {@render summary(receipt.amount, receipt.fee, receipt.total)}
    <div class="destination reference">
      <div><span>{t('Order ID')}</span><code dir="ltr">{receipt.reference}</code></div>
      <CopyButton text={receipt.reference} label={t('Copy') + ' · ' + t('Order ID')}/>
    </div>
    {#if receipt.warning}<p role="status">{receipt.warning}</p>{/if}
    {#if saved}
      <p role="status">{t('Saved')} · {saved}</p>
    {:else if !book.has(receipt.to)}
      {#if savingName}
        <label for={id + '-name'}>{t('Save as contact')}</label>
        <div class="field">
          <input id={id + '-name'} placeholder={t('Name')} bind:value={contact} maxlength="40"
            disabled={saving} onkeydown={e => { if (e.key === 'Enter') void save(); }}/>
          <button class="icon" disabled={saving || !contact.trim()} onclick={save}>{saving ? t('Loading…') : t('Save')}</button>
        </div>
      {:else}
        <button class="action" onclick={() => savingName = true}>{t('Save as contact')}</button>
      {/if}
    {/if}
    {#if issue}<p role="alert">{issue}</p>{/if}
    <button class="action" disabled={refreshing || saving} onclick={() => receipt && showReceipt(receipt.reference, receipt.to)}>
      {t('Activity')}{refreshing ? ' · ' + t('Loading…') : ''}
    </button>
    <button class="action primary" onclick={close}>{t('Done')}</button>
  {:else if review}
    <h3>{review.resume ? t('Pending') : t('Payment details')}</h3>
    {@render destination(review.to)}
    {@render summary(review.amount, review.fee, review.total, review.after)}
    {#if sending}
      <p class="progress" role="status"><Loader size={16}/>{t('Sending…')}</p>
      <p>Waiting for final confirmation. Don’t send this payment again.</p>
    {:else if paymentState.approval === 'unavailable'}
      <p role="status">Open the bundled Mac app to approve a payment.</p>
      <button class="action" onclick={edit}>{t('Back')}</button>
    {:else if !stillCurrent(review, snapshot)}
      <p role="alert">Wallet details changed. Check Activity and review again.</p>
      <button class="action" onclick={edit}>{t('Back')}</button>
    {:else}
      <p>{review.resume ? 'Finish this signed payment only. No new payment will be created.' : 'Check the full address. A final payment can’t be reversed.'}</p>
      {#if needsPassword}
        <label for={id + '-password'}>{t('Wallet password')}</label>
        <div class="field">
          <input id={id + '-password'} type="password" autocomplete="off" bind:value={password}
            onkeydown={e => { if (e.key === 'Enter' && !e.isComposing) void confirm(); }}/>
        </div>
        {#if paymentState.approval === 'password'}
          <label class="remember"><input type="checkbox" bind:checked={remember}/>Use Touch ID for future payments</label>
        {/if}
      {:else if paymentState.approval === 'touch'}
        <p>Approve with Touch ID or your Mac password.</p>
        <button class="link" onclick={() => manual = true}>Use wallet password</button>
      {/if}
      {#if issue}<p role="alert">{issue}</p>{/if}
      <button class="action primary" disabled={needsPassword && !password} onclick={confirm}>
        <ArrowUpRight size={16}/>{review.resume ? t('Resume payment') : t('Send') + ' ' + review.amount + ' ORN'}
      </button>
      <button class="action" onclick={edit}>{review.resume ? t('Back') : t('Edit')}</button>
    {/if}
  {:else if paymentState.blocked}
    <p role="alert">{paymentState.blocked}</p>
    <button class="action" disabled={refreshing} onclick={refresh}>{refreshing ? t('Loading…') : t('Try again')}</button>
  {:else if paymentState.pending}
    <h3>{t('Pending')}</h3>
    <p>A signed payment needs to finish first. Check the details before resuming.</p>
    {@render destination(paymentState.pending.to)}
    {@render summary(paymentState.pending.amount, paymentState.pending.fee, paymentState.pending.total)}
    {#if issue}<p role="alert">{issue}</p>{/if}
    {#if snapshot.overview.offline}
      <p>{t('Offline')}</p>
      <button class="action" disabled={refreshing} onclick={refresh}>{refreshing ? t('Loading…') : t('Try again')}</button>
    {:else}
      <button class="action primary" disabled={refreshing} onclick={begin}>{t('Review pending payment')}</button>
    {/if}
  {:else}
    <section>
      {#if paymentState.notice}<p role="status">{paymentState.notice}</p>{/if}
      <RecipientField {snapshot} {payments} {book} {focusAmount} bind:text bind:selected/>
      <label for={id}>{t('Amount')}</label>
      <div class="field amount">
        <input bind:this={amountInput} {id} placeholder="0" inputmode="decimal" autocomplete="off" maxlength="40"
          class:long={amount.length > 11} bind:value={amount} aria-invalid={!!value && !!(invalid || quote?.problem)}
          oninput={event => {
            if (event instanceof InputEvent && event.data === ',' && navigator.maxTouchPoints && (1.5).toLocaleString()[1] === ',') {
              event.currentTarget.value = event.currentTarget.value.replace(',', '.');
            }
          }}
          onkeydown={e => { if (e.key === 'Enter' && !e.isComposing) begin(); }}/>
        <span>ORN</span>
        <button class="icon" disabled={!available} onclick={() => amount = paymentState.most ?? ''}>{t('Max')}</button>
      </div>
      <div aria-live="polite">
        {#if value && invalid}
          <p role="alert">{invalid === 'precision' ? 'Use at most nine decimal places.' :
            invalid === 'zero' ? 'Enter an amount above zero.' : t('Enter an amount, such as 12 or 0.25.')}</p>
        {:else if quoting}
          <p>{t('Loading…')}</p>
        {:else if quoteFailed}
          <p role="alert">Couldn’t calculate the fee. <button class="link" onclick={() => retry++}>{t('Try again')}</button></p>
        {:else if quote?.problem}
          <p role="alert">{quote.problem}</p>
        {:else if quote?.amount && quote.fee && quote.total}
          {@render summary(quote.amount, quote.fee, quote.total, quote.after)}
        {/if}
      </div>
      {#if balance === null}
        <p role="status">{t(snapshot.overview.offline ? 'Offline' : snapshot.overview.validators ? 'Catching up' : 'Connecting')} · Balance unavailable.</p>
        <button class="action" disabled={refreshing} onclick={refresh}>{refreshing ? t('Loading…') : t('Try again')}</button>
      {:else if !available}
        <p role="status">There isn’t enough available ORN to cover a payment and its fee.</p>
      {/if}
      {#if issue}<p role="alert">{issue}</p>{/if}
      <button class="action primary" onclick={begin} disabled={!ready || refreshing}>
        {refreshing ? t('Loading…') : t('Review payment')}
      </button>
    </section>
  {/if}
</div>

<style>
  .send { color: var(--dim); font-size: 12.5px; padding-bottom: 28px; font-variant-numeric: tabular-nums; }
  .line, strong, dl div, .field, h3, .destination, .progress, .remember { display: flex; align-items: center; gap: 8px; }
  .line, dl div, .destination { justify-content: space-between; }
  .line, dl div { min-height: 32px; }
  .line span, dt { flex: none; }
  strong, dd { color: var(--ink); font-weight: 490; text-align: right; }
  section, dl, .reference { margin-top: 15px; border-top: 1px solid var(--stroke); padding-top: 16px; }
  dl { padding-top: 9px; }
  .total { color: var(--ink); font-weight: 550; }
  dd, code { user-select: text; -webkit-user-select: text; }
  h3 { margin: 22px 0 4px; color: var(--ink); font-size: 19px; font-weight: 530; letter-spacing: -.025em; }
  h3 :global(svg) { color: var(--good); }
  .destination { margin: 18px 0 8px; }
  .destination div { min-width: 0; }
  .destination strong { display: block; text-align: left; margin-top: 4px; }
  code { color: var(--quiet); display: block; margin-top: 5px; word-break: break-all; font: 11.5px/1.6 ui-monospace, Menlo, monospace; }
  label { display: block; margin: 17px 0 7px; }
  .field { border: 1px solid var(--stroke); border-radius: 8px; padding: 4px 5px 4px 11px; min-height: 41px; }
  .field:focus-within { border-color: var(--accent); }
  .field input, .field input:focus-visible { min-width: 0; flex: 1; outline: none; color: var(--ink); }
  .amount { min-height: 51px; }
  .amount input { font-size: 21px; letter-spacing: -.02em; }
  .amount input.long { font-size: 14px; }
  .remember input { appearance: auto; -webkit-appearance: checkbox; accent-color: var(--accent); }
  p { margin-top: 9px; line-height: 1.55; }
  .preview { border-bottom: 1px solid var(--stroke); margin: 0 0 10px; padding-bottom: 12px; }
  p[role="alert"] { color: var(--ink); border-left: 2px solid var(--accent); padding-left: 9px; }
  .progress { color: var(--ink); margin-top: 20px; }
  @media (prefers-reduced-motion: no-preference) { .progress :global(svg) { animation: spin 1s linear infinite; } }
  @keyframes spin { to { transform: rotate(360deg); } }
  .link { color: var(--accent); margin: 9px 0 0; }
  .action { width: 100%; margin-top: 12px; min-height: 36px; color: var(--ink); }
  .primary { margin-top: 18px; background: var(--ink); color: var(--background); font-weight: 550; }
  .primary:enabled:hover { background: var(--quiet); color: var(--background); }
</style>
