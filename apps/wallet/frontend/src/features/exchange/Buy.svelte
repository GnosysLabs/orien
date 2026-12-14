<script lang="ts">
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { amount, awaitingPayment, buyProblem, errorText, pricePerOrn, shown, validAddress } from '../../services/exchange.ts';
  import { plain } from '../../services/staking.ts';
  import { exchangeFailure, sample } from './copy.ts';
  import Pay from './Pay.svelte';
  import type { ExchangeSession } from './session.svelte.ts';

  let { session, refund: initial, mine }: { session: ExchangeSession; refund?: string | null; mine: () => void } = $props();
  const { t, format } = display();
  let orn = $state('');
  let sol = $state('');
  let refund = $state(untrack(() => initial) ?? '');
  let password = $state('');
  let asking = $state(false);
  let busy = $state(false);
  let issue = $state('');

  const book = $derived(session.book);
  const problem = $derived(buyProblem(orn, sol, book?.maxOrderSol ?? '0', book?.minPartSol ?? '0'));
  const price = $derived(pricePerOrn(amount(orn), amount(sol)));
  const addressOk = $derived(validAddress(refund, sample()));
  const wrong = $derived.by(() => {
    switch (problem) {
      case 'amount': return t('Enter an amount, such as 12 or 0.25.');
      case 'price': return t('Enter the SOL you will pay, such as 0.5.');
      case 'big': return format('One order can be at most {0} SOL.', shown(book?.maxOrderSol));
      case 'small': return format('One order must be at least {0} SOL.', shown(book?.minPartSol));
      default: return '';
    }
  });
  const ready = $derived(!!amount(orn) && !!amount(sol) && !problem && addressOk && !busy && !!book?.open && book.signedIn);
  const paying = $derived(session.order(session.paying));
  const open = $derived(session.paying !== undefined);

  function edit() { issue = ''; }
  async function create() {
    if (!ready) return;
    busy = true; issue = '';
    try {
      const made = await session.service.buy(plain(amount(orn)!), plain(amount(sol)!), refund.trim(), asking ? password : null);
      password = '';
      session.paying = made.id;
      orn = sol = '';
      await session.untilKnown(made.id);
    } catch (error) {
      const failure = exchangeFailure(errorText(error), t);
      if (failure.ask) asking = true;
      issue = failure.text;
    } finally { busy = false; }
  }
</script>

{#if open}
  <Pay {session} order={paying} back={() => session.paying = undefined} {mine}/>
{:else}
  <p class="lede">{t('Say how much ORN you want and how much SOL you will pay. You pay once, and the order sells to people for you.')}</p>
  <form onsubmit={e => { e.preventDefault(); void create(); }}>
    <label>
      <span class="row"><span>{t('ORN to buy')}</span></span>
      <span class="box"><input bind:value={orn} oninput={edit} inputmode="decimal" autocomplete="off" disabled={busy} placeholder="0"/><span class="unit">ORN</span></span>
    </label>
    <label>
      <span class="row"><span>{t('SOL you pay')}</span>{#if book}<small>{format('Most {0} SOL', shown(book.maxOrderSol))}</small>{/if}</span>
      <span class="box"><input bind:value={sol} oninput={edit} inputmode="decimal" autocomplete="off" disabled={busy} placeholder="0"/><span class="unit">SOL</span></span>
      {#if wrong}<small class="bad">{wrong}</small>{/if}
    </label>
    <dl><div><dt>{t('Price per ORN')}</dt><dd>{price ?? '—'} SOL</dd></div></dl>
    <label>
      <span class="row"><span>{t('Refund SOL address')}</span></span>
      <span class="box"><input bind:value={refund} oninput={edit} autocomplete="off" spellcheck="false" disabled={busy}
        placeholder={t('Your Solana address')}/></span>
      {#if refund.trim() && !addressOk}<small class="bad">{t('That is not a Solana address.')}</small>{/if}
      <small>{t('If the order is cancelled, any SOL left goes back here.')}</small>
    </label>
    {#if asking}
      <label><span class="row"><span>{t('Wallet password')}</span></span>
        <span class="box"><input type="password" bind:value={password} autocomplete="current-password" disabled={busy}/></span></label>
    {/if}
    {#if book && !book.signedIn}<p class="problem" role="alert">{t('Sign in to Orien Network under Community to use the exchange.')}</p>
    {:else if book && !book.open}<p class="problem" role="alert">{t('The exchange is closed right now.')}</p>{/if}
    {#if issue}<p class="problem" role="alert">{issue}</p>{/if}
    <button class="action primary" type="submit" disabled={!ready}>{#if busy}<span class="spinner"></span>{:else}{t('Create order')}{/if}</button>
  </form>
  {#if session.orders.some(awaitingPayment)}
    <p class="fine"><button class="link" onclick={() => session.paying = session.orders.find(awaitingPayment)?.id}>{t('Show the payment for my open order')}</button></p>
  {/if}
{/if}

<style>
  .lede { max-width: 640px; margin: 20px 0 0; }
  p { color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  form { display: grid; gap: 14px; max-width: 460px; margin-top: 18px; }
  label { display: grid; gap: 6px; }
  .row { display: flex; align-items: baseline; justify-content: space-between; color: var(--quiet); font-size: 12.5px; }
  .box { display: flex; align-items: center; gap: 8px; padding: 0 10px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 8px; }
  .box:focus-within { border-color: var(--accent); }
  input { flex: 1; min-width: 0; padding: 11px 2px; background: none; border: 0; color: var(--ink); font: inherit; font-size: 14px; outline: none; font-variant-numeric: tabular-nums; }
  .unit { color: var(--dim); font-size: 12.5px; }
  small { color: var(--dim); font-size: 12px; }
  .bad { color: var(--ink); }
  dl { display: grid; margin: 0; border-top: 1px solid var(--divider); }
  dl div { display: flex; justify-content: space-between; gap: 14px; padding: 9px 0; border-bottom: 1px solid var(--divider); font-size: 13px; }
  dt { color: var(--dim); }
  dd { margin: 0; font-variant-numeric: tabular-nums; }
  .problem { margin: 0; padding: 10px 12px; background: var(--surface); border-radius: 8px; color: var(--quiet); }
  .primary { background: var(--ink); color: var(--background); min-height: 38px; }
  .primary:enabled:hover { background: var(--accent); color: var(--background); }
  .primary:disabled { opacity: .45; }
  .fine { margin-top: 18px; }
  .link { color: var(--accent); }
  .link:hover { text-decoration: underline; }
  .spinner { width: 14px; height: 14px; border: 2px solid currentColor; border-right-color: transparent; border-radius: 50%; display: inline-block; animation: spin .7s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
