<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import CopyButton from '../../components/CopyButton.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { amountProblem, isSolanaAddress, type SolanaUnit, type TransferQuote, type TransferReceipt, type Transfers } from '../../services/payments.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import { compact } from '../activity/activity.ts';

  let { snapshot, unit, transfers, recipient, close, refreshWallet, sending = $bindable() }: {
    snapshot: Snapshot; unit: SolanaUnit; transfers: Transfers; recipient: string;
    close: () => void; refreshWallet: () => Promise<void> | undefined; sending: boolean;
  } = $props();

  const { t } = display();
  const owner = untrack(() => snapshot.overview.address);
  const payer = $derived(snapshot.solanaAddress);
  let quotedPayer = $state<string | null>();
  const id = $props.id();
  const preview = $derived(snapshot.payment?.approval === 'preview');
  const balance = $derived(snapshot.otherAssets?.find(a => a.unit === unit)?.balance);
  const contacts = $derived(Object.entries(snapshot.contacts ?? {}).filter(([address]) => isSolanaAddress(address, preview)));
  let input = $state(untrack(() => recipient));
  let amount = $state('');
  let review = $state<TransferQuote>();
  let receipt = $state<TransferReceipt>();
  let loading = $state(true);
  let quoting = $state(false);
  let issue = $state('');
  let active = true;
  const to = $derived(input.trim());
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

  async function setup() {
    if (sending) return;
    sending = true;
    issue = '';
    try {
      await transfers.setup(owner);
      if (active) await refreshWallet();
    } catch (error) { issue = String(error); }
    finally { sending = false; }
  }

  async function quote(maximum = false) {
    if (quoting || loading || sending || receipt || review) return;
    if (!isSolanaAddress(to, preview) || to === payer) {
      issue = 'Enter a different Solana wallet address.';
      return;
    }
    if (!maximum && (amountProblem(amount.trim()) || (unit === 'USDC' && (amount.trim().split('.')[1]?.length ?? 0) > 6))) {
      issue = 'Enter an amount above zero with up to ' + (unit === 'USDC' ? 6 : 9) + ' decimals.';
      return;
    }
    issue = '';
    quoting = true;
    try {
      quotedPayer = payer;
      const result = await transfers.quote(owner, unit, to, maximum ? null : amount.trim());
      if (!active) return;
      if (result.recipient !== to) throw 'Recipient changed. Check the address.';
      review = result;
      amount = result.amount;
    } catch (error) { issue = String(error); if (active) await status(); }
    finally { quoting = false; }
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
  {#if receipt}
    <h3>{receipt.state === 'finalized' ? t('Finalized') : receipt.state === 'confirmed' ? t('Confirmed')
      : pending ? t('Pending') : receipt.state === 'failed' ? 'Transfer failed' : 'Transfer expired'}</h3>
    <strong>{receipt.amount} {receipt.asset ?? 'SOL'}</strong>
    <span>{t('To')}</span>
    <code>{receipt.recipient}</code>
    <div class="line">{t('Signature')}<CopyButton text={receipt.signature} label={t('Signature')}/></div>
    <code>{receipt.signature}</code>
    {#if pending}<p role="status">Waiting for Solana to finalize this transfer. Don’t send it again.</p>{/if}
    <button class="action" onclick={close}>{t('Done')}</button>
  {:else if !payer}
    <h3>Set up Solana</h3>
    <p>Save this wallet’s public Solana address on this Mac to use SOL and USDC. No funds will move.</p>
    <button class="action primary" disabled={sending} onclick={setup}>{sending ? t('Loading…') : t('Set up')}</button>
  {:else if review}
    <h3>{t('Payment details')}</h3>
    <span>{t('To')} {snapshot.contacts?.[review.recipient] ?? ''}</span>
    <code>{review.recipient}</code>
    <dl>
      <div><dt>{t('Amount')}</dt><dd>{review.amount} {unit}</dd></div>
      <div><dt>{t('Network fee')}</dt><dd>{review.fee} SOL</dd></div>
      {#if review.account_deposit}<div><dt>USDC account deposit</dt><dd>{review.account_deposit} SOL</dd></div>{/if}
      {#if unit === 'SOL'}<div><dt>{t('Total')}</dt><dd>{review.total} SOL</dd></div>{/if}
      <div><dt>{t('Balance after')}</dt><dd>{review.after} {unit}</dd></div>
    </dl>
    <p>{preview ? 'Preview only. No funds will move.' : 'Check the full address. A final payment can’t be reversed.'}</p>
    <button class="action primary" disabled={sending || payer !== quotedPayer} onclick={send}>
      <ArrowUpRight size={15}/>{sending ? t('Sending…') : t('Send') + ' ' + review.amount + ' ' + unit}
    </button>
    <button class="action" disabled={sending} onclick={() => review = undefined}>{t('Edit')}</button>
  {:else}
    <div class="line">{t('From')}<strong>{snapshot.walletName || t('Your wallet')}</strong></div>
    <div class="line">{t('Available balance')}<strong>{balance ?? '—'} {unit}</strong></div>
    <form onsubmit={e => { e.preventDefault(); void quote(); }}>
      <label for={id + '-to'}>Solana {t('Address')}</label>
      <textarea id={id + '-to'} required disabled={quoting} rows="2" bind:value={input} spellcheck="false" autocomplete="off" autocapitalize="none"></textarea>
      {#if contacts.length}
        <select aria-label={t('Contacts')} disabled={quoting} value={snapshot.contacts?.[to] ? to : ''} onchange={e => input = e.currentTarget.value}>
          <option value="" disabled>{t('Contacts')}</option>
          {#each contacts as [address, name]}<option value={address}>{name} · {compact(address)}</option>{/each}
        </select>
      {/if}
      <label for={id + '-amount'}>{t('Amount')} · {unit}</label>
      <div class="amount">
        <input id={id + '-amount'} bind:value={amount} disabled={quoting} inputmode="decimal" placeholder="0.00" autocomplete="off" required/>
        <button type="button" class="action" disabled={!to || loading || quoting} onclick={() => quote(true)}>{t('Max')}</button>
      </div>
      <button class="action primary" type="submit" disabled={loading || quoting || !to || !amount.trim()}>
        {loading || quoting ? t('Loading…') : t('Review payment')}
      </button>
    </form>
  {/if}
  {#if issue}<p role="alert">{issue}</p>{/if}
</div>

<style>
  .transfer, form { display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; }
  .transfer { padding-bottom: 20px; color: var(--dim); font-size: 12.5px; font-variant-numeric: tabular-nums; }
  .line, dl div, .amount { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 26px; }
  strong, dd { color: var(--ink); font-weight: 500; text-align: right; }
  h3 { font-size: 18px; color: var(--ink); font-weight: 540; }
  code, textarea { color: var(--quiet); overflow-wrap: anywhere; font: 12px/1.45 ui-monospace, monospace; user-select: text; -webkit-user-select: text; }
  .amount, textarea, select { width: 100%; color: var(--ink); background: transparent; border-radius: 6px; border: 1px solid var(--stroke); padding: 9px; resize: none; }
  .amount { padding: 4px 5px 4px 10px; }
  .amount:focus-within { border-color: var(--accent); }
  input { min-width: 0; flex: 1; font-size: 15px; outline: none; }
  dl, form { border-top: 1px solid var(--stroke); padding-top: 12px; }
  p { line-height: 1.5; overflow-wrap: anywhere; }
  p[role="alert"] { color: var(--danger, #ed8181); }
  .primary { color: var(--background); background: var(--ink); margin-top: 6px; min-height: 36px; }
</style>
