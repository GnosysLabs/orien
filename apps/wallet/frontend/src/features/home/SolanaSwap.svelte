<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import ArrowRightLeft from '@lucide/svelte/icons/arrow-right-left';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import CopyButton from '../../components/CopyButton.svelte';
  import Mark from '../../components/Mark.svelte';
  import Modal from '../../components/Modal.svelte';
  import UnlockAddresses from '../../components/UnlockAddresses.svelte';
  import { lift, menuKey, popup } from '../../components/popup.ts';
  import { display } from '../../preferences.svelte.ts';
  import { formatAmount } from '../../services/amount.ts';
  import type { SwapCoin, SwapQuote, Swaps, SwapUnit, TransferReceipt } from '../../services/payments.ts';
  import type { Asset } from '../../services/wallet.ts';

  let { owner, initial, amount: preset = '', choices, client, usdt, setup, refreshWallet, openLink, buy, close }: {
    owner: string; initial: SwapUnit; choices: readonly Asset[]; client: Swaps;
    /** What to pay, already filled in (the Exchange asks for the SOL it still needs). */
    amount?: string;
    /** USDT's balance, from the portfolio client. Without it the pair is SOL and USDC only. */
    usdt?: () => Promise<string>;
    setup?: () => Promise<void>; refreshWallet: () => Promise<void> | undefined;
    openLink?: (url: string) => Promise<unknown>;
    /** After a swap into SOL: closes this and opens the Exchange on its Buy side. */
    buy?: () => void;
    close: () => void;
  } = $props();
  const { t, tr, format } = display();
  // SOL is always one side, a stablecoin the other. The arrows flip which side pays.
  let coin = $state<SwapCoin>(untrack(() => initial === 'SOL' ? 'USDC' : initial));
  let paySol = $state(untrack(() => initial === 'SOL'));
  const asset = $derived<SwapUnit>(paySol ? 'SOL' : coin);
  const to = $derived<SwapUnit>(paySol ? coin : 'SOL');
  const coins = $derived<SwapCoin[]>(usdt || coin === 'USDT' ? ['USDC', 'USDT'] : ['USDC']);
  let usdtBalance = $state<string | null>(null);
  $effect(() => {
    const read = usdt;
    if (!read) return;
    let current = true;
    read().then(value => { if (current) usdtBalance = value; }, () => {});
    return () => { current = false; };
  });
  const held = (unit: SwapUnit) => unit === 'USDT' ? usdtBalance : choices.find(a => a.unit === unit)?.balance ?? null;
  const glyph = (unit: SwapUnit) => unit === 'USDT' ? 'usdt' : unit;
  const balance = $derived(held(asset));
  let amount = $state(untrack(() => preset));
  const decimal = $derived(amount.trim().replace(',', '.'));
  const valid = $derived((asset === 'SOL' ? /^\d*(?:\.\d{0,9})?$/ : /^\d*(?:\.\d{0,6})?$/).test(decimal)
    && /[1-9]/.test(decimal));
  let quote = $state<SwapQuote>();
  let receipt = $state<TransferReceipt>();
  let busy = $state<'setup' | 'max' | 'quote' | 'approve'>();
  let checked = $state(false);
  let problem = $state('');
  let picking = $state(false);
  let picker = $state<HTMLButtonElement>();
  let active = true;
  let poll: ReturnType<typeof setTimeout>;
  let expiry: ReturnType<typeof setTimeout>;
  const expired = 'Your quote expired. Review the current rate to continue.';
  // A swap pays what its receipt's amount names ("100 USDT"), also when it was
  // reopened after the window closed. Paying a stablecoin means SOL came in.
  const paid = $derived(/(SOL|USDC|USDT)\s*$/.exec(receipt?.amount ?? '')?.[1] ?? receipt?.asset);
  const bought = $derived(!!buy && !!paid && paid !== 'SOL'
    && (receipt?.state === 'confirmed' || receipt?.state === 'finalized'));

  function reset() {
    clearTimeout(expiry);
    quote = undefined;
    problem = '';
  }

  function pick(next: SwapCoin) {
    picking = false;
    picker?.focus({ preventScroll: true });
    if (next === coin) return;
    reset();
    coin = next;
    // An amount of SOL still holds; an amount of the old coin doesn't.
    if (!paySol) amount = '';
  }

  // The coin menu lives outside the dialog: Esc closes the menu before the dialog hears it.
  function escape(_: HTMLElement) {
    const key = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.isComposing) return;
      event.preventDefault();
      event.stopPropagation();
      picking = false;
      picker?.focus({ preventScroll: true });
    };
    addEventListener('keydown', key, true);
    return { destroy: () => removeEventListener('keydown', key, true) };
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
    picking = false;
    problem = '';
    try {
      if (step === 'setup') {
        await setup?.();
      } else if (step === 'max') {
        const paying = asset;
        amount = (await client.max(owner, paying, to)).replaceAll(',', '');
        if (amount === '0') {
          amount = '';
          problem = paying === 'SOL' ? t("Not enough SOL to swap and pay Solana's fees.") : format('No {0} to swap.', paying);
        }
      } else if (step === 'quote' && valid && !quote) {
        const result = await client.quote(owner, asset, decimal, to);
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

{#snippet side(unit: SwapUnit)}
  {#if unit !== 'SOL' && coins.length > 1}
    <button class="coin" bind:this={picker} disabled={!!busy} aria-haspopup="menu" aria-expanded={picking}
      onclick={() => picking = !picking} onkeydown={menuKey}>
      <Mark unit={glyph(unit)} size={22}/>{unit}<ChevronDown size={14}/>
    </button>
  {:else}
    <span class="coin"><Mark unit={glyph(unit)} size={22}/>{unit}</span>
  {/if}
{/snippet}

<Modal title={t('Swap')} subtitle="Solana · Jupiter" {close} busy={busy === 'approve' || busy === 'setup'}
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
  {:else if quote}
    <!-- The review: hairline rows from edge to edge, label left, value right. -->
    <div class="review">
      <div class="row"><span>{t('You pay')}</span><strong>{quote.pay}</strong></div>
      <div class="row"><span>{t('Estimated receive')}</span><strong>{quote.receive}</strong></div>
      <div class="row"><span>{t('Minimum received')}</span><strong>{quote.minimum}</strong></div>
      <div class="row"><span>{t('Network fee')}</span>
        {#if quote.gasless}<strong class="free">{t('Paid by Jupiter')}</strong>{:else}<strong>{quote.fee}</strong>{/if}</div>
      <div class="row"><span>{t('Jupiter fee')}</span>
        {#if quote.jupiter_fee}<strong>{quote.jupiter_fee}</strong>{:else}<strong class="free">{t('None')}</strong>{/if}</div>
      <div class="row"><span>{t('Orien fee')}</span><strong class="free">{t('None')}</strong></div>
      {#if quote.deposit !== '0 SOL'}
        <div class="row"><span>{format('{0} account deposit', quote.token ?? coin)}</span><strong>{quote.deposit}</strong></div>
      {/if}
    </div>
  {:else}
    <div class="pairing">
      {@render side(asset)}
      <button class="action flip" disabled={!!busy} title={to + ' → ' + asset} aria-label={to + ' → ' + asset}
        onclick={() => { reset(); paySol = !paySol; amount = ''; }}><ArrowRightLeft size={17}/></button>
      {@render side(to)}
    </div>
    {#if picking && picker}
      <div class="dropdown coins" role="menu" aria-label={t('Stablecoin')} use:lift
        use:popup={{ trigger: picker, close: () => picking = false }} use:escape>
        {#each coins as unit (unit)}
          {@const value = held(unit)}
          <button role="menuitem" class:highlight={unit === coin} onclick={() => pick(unit)}>
            <Mark unit={glyph(unit)} size={17}/><span>{unit}</span>
            <span class="held">{value == null ? '—' : formatAmount(value, false)}</span>
          </button>
        {/each}
      </div>
    {/if}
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
  {#if problem}
    <p role="alert">{problem}</p>
  {:else if amount && !valid && !receipt}
    <p role="alert">{t('Enter an amount, such as 12 or 0.25.')}</p>
  {/if}
  {#snippet footer()}
    {#if receipt && bought}
      <button class="action primary" onclick={buy}><Mark unit="ORN" size={17}/>{t('Buy ORN')}</button>
      <button class="action" onclick={close}>{t('Done')}</button>
    {:else if receipt}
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
  .row { display: flex; align-items: center; justify-content: space-between; gap: 10px; color: var(--dim); font-size: 13px; }
  strong, b { font-weight: 540; color: var(--ink); }

  /* SOL on one side, the stablecoin on the other, the arrows between. */
  .pairing { display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); align-items: center; gap: 10px; }
  .pairing > :first-child { justify-self: start; }
  .pairing > :last-child { justify-self: end; }
  .coin { display: inline-flex; align-items: center; gap: 8px; min-height: 42px; padding: 0 12px 0 9px; border: 1px solid var(--stroke);
    border-radius: 12px; font-size: 16px; font-weight: 560; color: var(--ink); white-space: nowrap; }
  button.coin :global(svg) { color: var(--dim); margin-inline-start: -2px; }
  button.coin:enabled:hover { background: var(--surface); }
  button.coin[aria-expanded="true"] { border-color: var(--accent); }
  .flip { width: 42px; min-height: 42px; padding: 0; border-radius: 12px; }
  .coins { min-width: max(190px, var(--trigger-width, 0px)); font-variant-numeric: tabular-nums; }
  .coins .held { margin-inline-start: auto; padding-inline-start: 16px; color: var(--dim); }

  .entry { display: grid; gap: 14px; padding: 16px; background: var(--surface); border-radius: 16px;
    border: 1px solid var(--stroke); font-variant-numeric: tabular-nums; }
  .entry .row:first-child { flex-wrap: wrap; row-gap: 4px; }
  .entry .row span { margin-inline-start: auto; text-align: right; }
  .entry b, .entry button { flex: none; white-space: nowrap; }
  /* Keep WebKit's default text field width out of the grid's minimum size. */
  input { flex: 1; width: 0; min-width: 0; font-size: 24px; background: none; border: 0; color: var(--ink); }
  input[aria-invalid="true"] { color: var(--danger, #e35c53); }

  /* Lines reach the dialog's edges; the text keeps the dialog's padding. */
  .review { --gutter: 26px; display: grid; margin-inline: calc(var(--gutter) * -1); border-top: 1px solid var(--stroke);
    font-variant-numeric: tabular-nums; }
  .review .row { flex-wrap: wrap; row-gap: 2px; min-height: 42px; padding: 10px var(--gutter); border-bottom: 1px solid var(--stroke); }
  .review strong { margin-inline-start: auto; text-align: right; }
  .review .free { color: var(--good); }

  p { line-height: 1.5; overflow-wrap: anywhere; }
  [role="alert"] { color: var(--danger, #e35c53); font-size: 13px; }
  .link { color: var(--accent); }
  .link:hover { opacity: .75; }
  /* The unlock strip's lines reach the dialog's edges. */
  .edge { --gutter: 26px; }
  .edge :global(.unlock) { margin-top: 0; }
</style>
