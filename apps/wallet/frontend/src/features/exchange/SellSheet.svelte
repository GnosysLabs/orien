<script lang="ts">
  import { untrack } from 'svelte';
  import { onMount, tick } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import { amount, errorText, pricePerOrn, sellQuote, shown, validAddress, type Offer } from '../../services/exchange.ts';
  import { plain, toUnits } from '../../services/staking.ts';
  import { exchangeFailure, sample } from './copy.ts';
  import type { ExchangeSession } from './session.svelte.ts';

  let { session, offer, balance, payout: initial, close, done }: {
    session: ExchangeSession; offer: Offer; balance: string | null; payout?: string | null;
    close: () => void; done: (id: string) => void;
  } = $props();
  const { t, format } = display();
  let text = $state('');
  let payout = $state(untrack(() => initial) ?? '');
  let password = $state('');
  let asking = $state(false);
  let busy = $state(false);
  let issue = $state('');
  let finished = $state(false);
  let field = $state<HTMLInputElement>();
  let dialog = $state<HTMLDivElement>();
  let sent = $state('');

  const min = $derived(session.book?.minPartSol ?? '0');
  const quote = $derived(sellQuote(offer, text, min, balance));
  const addressOk = $derived(validAddress(payout, sample()));
  const wrong = $derived.by(() => {
    if (!text.trim() || !quote.problem) return '';
    switch (quote.problem) {
      case 'amount': return t('Enter an amount, such as 12 or 0.25.');
      case 'more': return format('This order only wants {0} ORN.', shown(offer.orn));
      case 'least': return format('Sell at least {0} ORN to this order.', shown(plain(quote.least ?? 0n)));
      case 'leaves': return format('Sell up to {0} ORN, or all {1}.', shown(plain(quote.most ?? 0n)), shown(offer.orn));
      case 'whole': return format('This order only takes all {0} ORN at once.', shown(offer.orn));
      case 'balance': return t('That is more ORN than this wallet holds.');
    }
    return '';
  });
  const badAddress = $derived(!!payout.trim() && !addressOk);
  const ready = $derived(!!text.trim() && !quote.problem && addressOk && !busy && !!session.book?.open
    && session.book.signedIn && session.book.fillerReady);
  const price = $derived(pricePerOrn(toUnits(offer.orn), toUnits(offer.sol)));
  const rest = $derived(quote.whole ? 0n : (toUnits(offer.orn) ?? 0n) - quote.orn);

  onMount(() => { void tick().then(() => (field ?? dialog)?.focus()); });
  function edit() { issue = ''; }
  async function submit() {
    if (!ready) return;
    busy = true; issue = '';
    try {
      const result = await session.service.sell(offer.id, plain(quote.orn), payout.trim(), asking ? password : null);
      password = '';
      sent = result.id;
      finished = true;
      void session.refresh();
    } catch (error) {
      const failure = exchangeFailure(errorText(error), t);
      if (failure.ask) asking = true;
      issue = failure.text;
    } finally { busy = false; }
  }
  function keydown(event: KeyboardEvent) {
    if (event.key === 'Escape' && !busy) { event.stopPropagation(); close(); }
  }
</script>

<svelte:window onkeydown={keydown}/>
<div class="overlay">
  <button class="veil" tabindex="-1" aria-label={t('Cancel')} disabled={busy} onclick={close}></button>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={t('Sell ORN to this order')} tabindex="-1" bind:this={dialog}>
    <div class="bar"><h3>{t('Sell ORN to this order')}</h3>
      <button class="icon" disabled={busy} aria-label={t('Close')} onclick={close}><X size={16}/></button></div>
    {#if finished}
      <div class="finished">
        <span class="tick"><Check size={22} strokeWidth={2.6}/></span>
        <strong>{format('Selling {0} ORN', shown(plain(quote.orn)))}</strong>
        <p>{format('You get {0} SOL at your address once the sale settles. Follow it under My orders.', shown(plain(quote.sol)))}</p>
        <button class="action primary" onclick={() => done(sent)}>{t('My orders')}</button>
      </div>
    {:else}
      <dl>
        <div><dt>{t('Buyer')}</dt><dd>{offer.name ?? offer.seller.slice(0, 8)}</dd></div>
        <div><dt>{t('Wants')}</dt><dd>{shown(offer.orn)} ORN</dd></div>
        <div><dt>{t('Pays')}</dt><dd>{shown(offer.sol)} SOL</dd></div>
        <div><dt>{t('Price per ORN')}</dt><dd>{price ?? '—'} SOL</dd></div>
      </dl>
      <label>
        <span class="row"><span>{t('ORN to sell')}</span>
          <small>{#if balance}{format('{0} ORN available', balance)}{/if}</small></span>
        <span class="box">
          <input bind:this={field} bind:value={text} oninput={edit} inputmode="decimal" autocomplete="off" disabled={busy}
            placeholder="0" onkeydown={e => { if (e.key === 'Enter') void submit(); }}/>
          <span class="unit">ORN</span>
          <button class="max" type="button" disabled={busy} onclick={() => { text = offer.orn; edit(); }}>{t('All')}</button>
        </span>
        {#if wrong}<small class="bad">{wrong}</small>{/if}
      </label>
      <label>
        <span class="row"><span>{t('Send my SOL to')}</span></span>
        <span class="box"><input bind:value={payout} oninput={edit} autocomplete="off" spellcheck="false" disabled={busy}
          placeholder={t('Your Solana address')} onkeydown={e => { if (e.key === 'Enter') void submit(); }}/></span>
        {#if badAddress}<small class="bad">{t('That is not a Solana address.')}</small>{/if}
      </label>
      <dl>
        <div><dt>{t('You get')}</dt><dd><b>{amount(text) && !quote.problem ? shown(plain(quote.sol)) : '—'} SOL</b></dd></div>
        {#if !quote.problem && rest > 0n}<div><dt>{t('Left on the order')}</dt><dd>{shown(plain(rest))} ORN</dd></div>{/if}
      </dl>
      <p class="fine">{format('A part must be worth at least {0} SOL, and leave at least that much, or you sell all of it.', shown(min))}</p>
      {#if asking}
        <label><span class="row"><span>{t('Wallet password')}</span></span>
          <span class="box"><input type="password" bind:value={password} autocomplete="current-password" disabled={busy}
            onkeydown={e => { if (e.key === 'Enter') void submit(); }}/></span></label>
      {/if}
      {#if session.book && !session.book.signedIn}<p class="problem" role="alert">{t('Sign in to Orien Network under Community to use the exchange.')}</p>
      {:else if session.book && !session.book.open}<p class="problem" role="alert">{t('The exchange is closed right now.')}</p>
      {:else if session.book && !session.book.fillerReady}<p class="problem" role="status">{t('Selling is getting ready. Try again in a moment.')}</p>{/if}
      {#if issue}<p class="problem" role="alert">{issue}</p>{/if}
      <div class="buttons">
        <button class="action" disabled={busy} onclick={close}>{t('Cancel')}</button>
        <button class="action primary" disabled={!ready} onclick={() => void submit()}>{#if busy}<span class="spinner"></span>{:else}{t('Sell ORN')}{/if}</button>
      </div>
    {/if}
  </div>
</div>

<style>
  .overlay { position: fixed; inset: 0; z-index: 14; display: grid; place-items: center; }
  .veil { position: absolute; inset: 0; background: #0007; width: 100%; height: 100%; }
  .dialog { position: relative; outline: none; background: var(--panel); padding: 15px 20px 20px; width: min(430px, 94vw); max-height: 88vh; overflow: auto;
    border-radius: 15px; border: 1px solid var(--stroke); box-shadow: 0 18px 58px #0004; display: grid; gap: 14px; font-size: 13px; }
  .bar { display: flex; align-items: center; justify-content: space-between; }
  h3 { margin: 0; font-size: 15px; font-weight: 560; }
  small { color: var(--dim); font-size: 12px; }
  label { display: grid; gap: 6px; }
  .row { display: flex; align-items: baseline; justify-content: space-between; color: var(--quiet); font-size: 12.5px; }
  .box { display: flex; align-items: center; gap: 8px; padding: 0 10px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 8px; }
  .box:focus-within { border-color: var(--accent); }
  input { flex: 1; min-width: 0; padding: 11px 2px; background: none; border: 0; color: var(--ink); font: inherit; font-size: 14px; outline: none; font-variant-numeric: tabular-nums; }
  .unit { color: var(--dim); font-size: 12.5px; }
  .max { font-size: 11.5px; color: var(--quiet); background: var(--selected); border-radius: 5px; padding: 3px 8px; }
  .max:hover:enabled { color: var(--ink); }
  .bad { color: var(--ink); }
  dl { display: grid; margin: 0; border-top: 1px solid var(--divider); }
  dl div { display: flex; justify-content: space-between; gap: 14px; padding: 9px 0; border-bottom: 1px solid var(--divider); }
  dt { color: var(--dim); }
  dd { margin: 0; font-variant-numeric: tabular-nums; text-align: right; overflow-wrap: anywhere; }
  .fine { margin: -4px 0 0; color: var(--dim); font-size: 12px; line-height: 1.5; }
  .problem { margin: 0; padding: 10px 12px; background: var(--surface); border-radius: 8px; line-height: 1.5; color: var(--quiet); }
  .buttons { display: flex; gap: 8px; }
  .buttons .action { flex: 1; min-height: 38px; }
  .primary { background: var(--ink); color: var(--background); }
  .primary:enabled:hover { background: var(--accent); color: var(--background); }
  .primary:disabled { opacity: .45; }
  .finished { display: grid; gap: 8px; justify-items: center; text-align: center; padding: 14px 0 4px; }
  .finished p { margin: 0 0 10px; color: var(--dim); }
  .finished strong { font-size: 17px; font-weight: 540; letter-spacing: -.02em; }
  .finished .action { width: 100%; min-height: 38px; }
  .tick { display: grid; place-items: center; width: 46px; height: 46px; border-radius: 50%; background: var(--selected); color: var(--good); }
  .spinner { width: 14px; height: 14px; border: 2px solid currentColor; border-right-color: transparent; border-radius: 50%; display: inline-block; animation: spin .7s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
