<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import ArrowRightLeft from '@lucide/svelte/icons/arrow-right-left';
  import CopyButton from '../../components/CopyButton.svelte';
  import Mark from '../../components/Mark.svelte';
  import Modal from '../../components/Modal.svelte';
  import UnlockAddresses from '../../components/UnlockAddresses.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { SolanaUnit, SwapQuote, Swaps, TransferReceipt } from '../../services/payments.ts';
  import type { Asset } from '../../services/wallet.ts';

  let { owner, initial, choices, client, setup, refreshWallet, openLink, close }: {
    owner: string; initial: SolanaUnit; choices: readonly Asset[]; client: Swaps;
    setup?: () => Promise<void>; refreshWallet: () => Promise<void> | undefined;
    openLink?: (url: string) => Promise<unknown>; close: () => void;
  } = $props();
  const { t, tr, format } = display();
  let asset = $state<SolanaUnit>(untrack(() => initial));
  const to = $derived(asset === 'SOL' ? 'USDC' : 'SOL');
  const balance = $derived(choices.find(a => a.unit === asset)?.balance);
  let amount = $state('');
  const decimal = $derived(amount.trim().replace(',', '.'));
  const valid = $derived((asset === 'SOL' ? /^\d*(?:\.\d{0,9})?$/ : /^\d*(?:\.\d{0,6})?$/).test(decimal)
    && /[1-9]/.test(decimal));
  let quote = $state<SwapQuote>();
  let receipt = $state<TransferReceipt>();
  let busy = $state<'setup' | 'max' | 'quote' | 'approve'>();
  let checked = $state(false);
  let problem = $state('');
  let active = true;
  let poll: ReturnType<typeof setTimeout>;
  let expiry: ReturnType<typeof setTimeout>;
  const expired = 'Your quote expired. Review the current rate to continue.';

  function reset() {
    clearTimeout(expiry);
    quote = undefined;
    problem = '';
  }

  function show(result: TransferReceipt) {
    if (!active) return;
    const changed = receipt?.state !== result.state;
    receipt = result;
    problem = '';
    if (changed && (result.state === 'confirmed' || result.state === 'finalized')) void refreshWallet();
    if (result.state === 'confirmed' || result.state === 'pending') poll = setTimeout(status, 4500);
  }

  // Reopen an outstanding transaction even if the original window closed.
  async function status() {
    try {
      const result = await client.status(owner);
      if (!active) return;
      if (result && (receipt || result.state === 'pending' || result.state === 'confirmed')) show(result);
      checked = true;
    } catch (e) {
      if (!active) return;
      problem = tr(String(e));
      poll = setTimeout(status, 6000);
    }
  }

  onMount(() => {
    void status();
    return () => { active = false; clearTimeout(poll); clearTimeout(expiry); };
  });

  async function act(step: NonNullable<typeof busy>) {
    if (busy || receipt || !checked) return;
    busy = step;
    problem = '';
    try {
      if (step === 'setup') {
        await setup?.();
      } else if (step === 'max') {
        amount = (await client.max(owner, asset)).replaceAll(',', '');
        if (amount === '0') {
          amount = '';
          problem = t(asset === 'SOL' ? "Not enough SOL to swap and pay Solana's fees." : 'No USDC to swap.');
        }
      } else if (step === 'quote' && valid && !quote) {
        const result = await client.quote(owner, asset, decimal);
        if (!active) return;
        quote = result;
        expiry = setTimeout(() => { reset(); problem = t(expired); }, 60_000);
      } else if (step === 'approve' && quote) {
        clearTimeout(expiry);
        show(await client.approve(owner, quote.id));
      }
    } catch (e) {
      reset();
      problem = tr(String(e));
      if (step === 'approve' && active) {
        checked = false;
        await status();
      }
    } finally { busy = undefined; }
  }

  async function explore() {
    if (!receipt || !openLink) return;
    const url = 'https://explorer.solana.com/tx/' + encodeURIComponent(receipt.signature);
    try { await openLink(url); }
    catch { problem = format('Couldn’t open {0}.', url); }
  }
</script>

<Modal title={t('Swap SOL and USDC')} subtitle="Solana · Jupiter" {close} busy={busy === 'approve' || busy === 'setup'}
  submit={() => { if (!setup && !quote && valid) void act('quote'); }}>
  {#if receipt}
    <p role="status">{receipt.state === 'finalized' ? t('Swap complete.') : receipt.state === 'confirmed' ? t('Swap confirmed.')
      : receipt.state === 'failed' ? t('The swap failed. No exchange took place.')
      : receipt.state === 'expired' ? t('The transaction expired before confirmation.') : t('Confirming…')}</p>
    <div class="row"><code>{receipt.signature.slice(0, 12)}…{receipt.signature.slice(-8)}</code>
      <CopyButton text={receipt.signature} label={t('Copy')}/></div>
    {#if openLink}<button class="link" onclick={explore}>{t('View transaction ↗')}</button>{/if}
  {:else if setup}
    <div class="edge"><UnlockAddresses unlock={() => act('setup')} disabled={!checked}/></div>
  {:else}
    <div class="pairing">
      <span><Mark unit={asset} size={24}/>{asset}</span>
      <button class="action" disabled={!!busy} title={to + ' → ' + asset} aria-label={to + ' → ' + asset}
        onclick={() => { reset(); asset = to; amount = ''; }}><ArrowRightLeft size={17}/></button>
      <span><Mark unit={to} size={24}/>{to}</span>
    </div>
    {#if quote}
      <div class="review">
        <div class="row">{t('You pay')}<strong>{quote.pay}</strong></div>
        <div class="row">{t('Estimated receive')}<strong>{quote.receive}</strong></div>
        <div class="row">{t('Minimum received')}<strong>{quote.minimum}</strong></div>
        <div class="row">{t('Network fee')}<strong>{quote.fee}</strong></div>
        {#if quote.deposit !== '0 SOL'}<div class="row">{t('USDC account deposit')}<strong>{quote.deposit}</strong></div>{/if}
      </div>
    {:else}
      <div class="entry">
        <div class="row">
          <label for="swap-amount">{t('You pay')}</label>
          {#if balance != null}<span>{t('Available')} · {balance} {asset}</span>{/if}
        </div>
        <div class="row">
          <input id="swap-amount" inputmode="decimal" autocomplete="off" placeholder="0" bind:value={amount}
            disabled={!!busy} aria-invalid={!!amount && !valid} oninput={() => problem = ''}/>
          <b>{asset}</b>
          <button class="action" disabled={!!busy || !checked} onclick={() => act('max')}>{t('Max')}</button>
        </div>
      </div>
    {/if}
  {/if}
  {#if problem}
    <p role="alert">{problem}</p>
  {:else if amount && !valid && !receipt}
    <p role="alert">{t('Enter an amount, such as 12 or 0.25.')}</p>
  {/if}
  {#snippet footer()}
    {#if receipt}
      <button class="action primary" onclick={close}>{t('Done')}</button>
    {:else if setup}
      <button class="action" disabled={busy === 'setup'} onclick={close}>{t('Cancel')}</button>
    {:else if quote}
      <button class="action primary" disabled={!!busy} onclick={() => act('approve')}>{busy ? t('Submitting…') : t('Swap') + ' ' + quote.pay}</button>
      <button class="action" disabled={!!busy} onclick={reset}>{t('Back')}</button>
    {:else}
      <button class="action primary" disabled={!!busy || !checked || !valid} onclick={() => act('quote')}>
        {t(busy || !checked ? 'Checking…' : 'Review swap')}
      </button>
    {/if}
  {/snippet}
</Modal>

<style>
  .row, .pairing, .pairing span { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  .pairing { padding: 4px; font-size: 17px; font-weight: 550; }
  .pairing button { width: 42px; padding: 0; justify-content: center; }
  .entry, .review { display: grid; gap: 14px; padding: 16px; background: var(--surface); border-radius: 16px;
    border: 1px solid var(--stroke); font-variant-numeric: tabular-nums; }
  .row { color: var(--dim); font-size: 13px; }
  .entry .row:first-child { flex-wrap: wrap; row-gap: 4px; }
  .entry .row span { margin-inline-start: auto; }
  .entry b, .entry button { flex: none; white-space: nowrap; }
  .row span, strong { text-align: right; }
  strong, b { font-weight: 540; color: var(--ink); }
  .review .row:nth-child(2) { padding-bottom: 14px; border-bottom: 1px solid var(--stroke); }
  /* Keep WebKit's default text field width out of the grid's minimum size. */
  input { flex: 1; width: 0; min-width: 0; font-size: 24px; background: none; border: 0; color: var(--ink); }
  input[aria-invalid="true"] { color: var(--danger, #e35c53); }
  p { line-height: 1.5; overflow-wrap: anywhere; }
  [role="alert"] { color: var(--danger, #e35c53); font-size: 13px; }
  .link { color: var(--accent); }
  /* The unlock strip's lines reach the dialog's edges. */
  .edge { --gutter: 26px; }
  .edge :global(.unlock) { margin-top: 0; }
</style>
