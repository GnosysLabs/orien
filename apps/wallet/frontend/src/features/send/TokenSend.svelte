<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import Check from '@lucide/svelte/icons/circle-check';
  import Sender from './Sender.svelte';
  import SendForm from './SendForm.svelte';
  import PaymentAddress from './PaymentAddress.svelte';
  import PaymentSummary from './PaymentSummary.svelte';
  import SaveContact from './SaveContact.svelte';
  import { sendMessage } from './copy.ts';
  import CopyButton from '../../components/CopyButton.svelte';
  import UnlockAddresses from '../../components/UnlockAddresses.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { addressProblem, addressText, amountProblem, destinations, type Payments, type Recipient,
    type SolanaUnit, type TransferQuote, type TransferReceipt, type Transfers } from '../../services/payments.ts';
  import type { Snapshot } from '../../services/wallet.ts';

  let { snapshot, unit, payments, transfers, recipient, close, refreshWallet, sending = $bindable() }: {
    snapshot: Snapshot; unit: SolanaUnit; payments: Payments; transfers: Transfers; recipient: string;
    close: () => void; refreshWallet: () => Promise<void> | undefined; sending: boolean;
  } = $props();

  const { t, format } = display();
  const owner = untrack(() => snapshot.overview.address);
  const payer = $derived(snapshot.solanaAddress);
  let quotedPayer = $state<string | null>();
  const book = $derived(destinations(snapshot, unit));
  let text = $state(untrack(() => recipient));
  let selected = $state.raw<Recipient>();
  let lastRecipient = $state<string>();
  let saving = $state(false);
  let maximum = $state.raw<TransferQuote>();
  let amount = $state('');
  let review = $state<TransferQuote>();
  let receipt = $state<TransferReceipt>();
  let loading = $state(true);
  let quoting = $state(false);
  let issue = $state('');
  let active = true;
  const to = $derived(addressText(text, unit));
  // The lookalike address the person has checked and still wants to pay.
  let checked = $state('');
  const problem = $derived(addressProblem(to, snapshot, book, unit));
  const valid = $derived(!problem || (typeof problem === 'object' && checked === to));
  const ready = $derived(valid && !amountProblem(amount.trim(), unit));
  const pending = $derived(receipt?.state === 'pending' || receipt?.state === 'confirmed');

  onMount(() => {
    void status();
    return () => { active = false; };
  });

  // An ambiguous response may already have a signature on disk. Only check
  // that signature, never submit again while it is unresolved.
  async function status() {
    try {
      const previous = await transfers.receipt(owner);
      if (!active) return;
      if (previous?.state === 'finalized') lastRecipient = previous.recipient;
      if (previous && (previous.signature === receipt?.signature || previous.state === 'pending' || previous.state === 'confirmed')) {
        if (previous.state !== receipt?.state) void refreshWallet();
        receipt = previous;
        issue = '';
      }
    } catch (error) { if (active) issue = String(error); }
    finally { loading = false; }
  }

  $effect(() => {
    if (!pending) return;
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      await status();
      if (!cancelled) timer = setTimeout(poll, 4000);
    };
    timer = setTimeout(poll, 2500);
    return () => { cancelled = true; clearTimeout(timer); };
  });

  // Errors show inside the unlock strip, like everywhere else it appears.
  async function setup() {
    if (sending) return;
    sending = true;
    issue = '';
    try {
      await transfers.setup(owner);
      if (active) await refreshWallet();
    } finally { sending = false; }
  }

  async function quote(useMax = false) {
    if (quoting || loading || sending || receipt || review || !payer || !valid || (!useMax && !ready)) return;
    const target = to;
    const source = payer;
    const requested = amount.trim();
    issue = '';
    quoting = true;
    try {
      const result = await transfers.quote(owner, unit, target, useMax ? null : requested);
      if (!active) return;
      if (result.recipient !== target || to !== target || source !== payer ||
        snapshot.overview.address !== owner || requested !== amount.trim()) throw 'Payment changed. Check the details again.';
      amount = result.amount;
      quotedPayer = source;
      // Max only fills the form. Review always requests a fresh, exact quote.
      if (useMax) maximum = result;
      else review = result;
    } catch (error) {
      maximum = undefined;
      issue = sendMessage(String(error), t, format);
      if (active) await status();
    } finally { quoting = false; }
  }

  async function send() {
    if (sending || !review || payer !== quotedPayer || snapshot.overview.address !== owner) return;
    sending = true;
    issue = '';
    try {
      receipt = await transfers.send(owner, review.id);
      if (active) void refreshWallet();
    } catch (error) {
      issue = String(error);
      if (active) await status();
    } finally { review = undefined; sending = false; }
  }
</script>

<div class="transfer">
  <Sender {snapshot} {unit} receipt={!!receipt}/>
  {#if receipt}
    {@const finalized = receipt.state === 'finalized'}
    <h3 role="status">
      {#if finalized}<Check size={22}/>{/if}
      {receipt.amount} {receipt.asset ?? 'SOL'} · {finalized ? t('Finalized') : receipt.state === 'confirmed' ? t('Confirmed')
        : pending ? t('Pending') : receipt.state === 'failed' ? 'Transfer failed' : 'Transfer expired'}
    </h3>
    <PaymentAddress address={receipt.recipient} {book} {selected}/>
    <div class="line">{t('Signature')}<CopyButton text={receipt.signature} label={t('Signature')}/></div>
    <code>{receipt.signature}</code>
    {#if pending}<p role="status">Waiting for Solana to finalize this transfer. Don’t send it again.</p>{/if}
    {#if finalized}
      <SaveContact {owner} address={receipt.recipient} {payments} known={book.has(receipt.recipient)} {refreshWallet} bind:saving/>
    {/if}
    <button class="action primary" disabled={saving} onclick={close}>{t('Done')}</button>
  {:else if !payer}
    <UnlockAddresses unlock={setup} disabled={loading}/>
  {:else if review}
    <h3>{t('Payment details')}</h3>
    <PaymentAddress address={review.recipient} {book} {selected}/>
    <PaymentSummary {unit} amount={review.amount} fee={review.fee} total={review.total} after={review.after} deposit={review.account_deposit}/>
    {#if payer !== quotedPayer}
      <p role="alert">Wallet details changed. Check Activity and review again.</p>
    {:else}
      <p>Check the full address. A final payment can’t be reversed.</p>
      <button class="action primary" disabled={sending} onclick={send}>
        <ArrowUpRight size={16}/>{sending ? t('Sending…') : t('Send') + ' ' + review.amount + ' ' + unit}
      </button>
    {/if}
    <button class="action" disabled={sending} onclick={() => review = undefined}>{t('Edit')}</button>
  {:else}
    <SendForm {snapshot} {payments} {book} {unit} {lastRecipient} bind:text bind:selected bind:checked bind:amount
      {ready} busy={loading || quoting} disabled={quoting} canMax={valid && !loading}
      max={() => quote(true)} review={() => quote()}>
      {#if maximum && maximum.recipient === to && maximum.amount === amount && payer === quotedPayer}
        <PaymentSummary {unit} amount={maximum.amount} fee={maximum.fee} total={maximum.total} after={maximum.after} deposit={maximum.account_deposit}/>
      {/if}
    </SendForm>
  {/if}
  {#if issue}<p role="alert">{issue}</p>{/if}
</div>

<style>
  .transfer { padding-bottom: 28px; color: var(--dim); font-size: 12.5px; font-variant-numeric: tabular-nums; }
  .line, h3 { display: flex; align-items: center; gap: 8px; }
  .line { justify-content: space-between; margin-top: 15px; border-top: 1px solid var(--stroke); padding-top: 12px; margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  h3 { margin: 22px 0 4px; font-size: 19px; color: var(--ink); font-weight: 530; letter-spacing: -.025em; }
  h3 :global(svg) { color: var(--good); }
  code { display: block; color: var(--quiet); overflow-wrap: anywhere; font: 11.5px/1.6 ui-monospace, Menlo, monospace; user-select: text; -webkit-user-select: text; }
  p { margin-top: 9px; line-height: 1.55; overflow-wrap: anywhere; }
  p[role="alert"] { color: var(--ink); border-left: 2px solid var(--accent); padding-left: 9px; }
  .action { width: 100%; margin-top: 12px; min-height: 36px; color: var(--ink); }
  .primary { color: var(--background); background: var(--ink); margin-top: 18px; font-weight: 550; }
  .primary:enabled:hover { background: var(--quiet); color: var(--background); }
</style>
