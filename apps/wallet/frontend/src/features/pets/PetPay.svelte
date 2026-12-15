<script lang="ts">
  // Paying for an Orien or its food in ORN: the order is made first, naming
  // this wallet's next payment, then that payment goes to Orien Pets. The egg
  // hatches (or the pantry fills) once the network shows it, usually within
  // a minute; if the app is closed by then, the Market does it anyway.
  import { onMount, untrack } from 'svelte';
  import Modal from '../../components/Modal.svelte';
  import { ornText, shortAddress } from '../../components/format.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Act } from '../../services/messages.ts';
  import { zone, type PetState } from '../../services/pets.ts';
  import { problem } from '../messages/model.ts';
  import { useMessages } from '../messages/mailbox.svelte.ts';
  import Orien from './Orien.svelte';
  import { matches, payIssue, petWallet, reviewPet, stillCurrent, type PetPayment } from './pay.ts';

  let { item, meals, offer, act, close, done }: {
    item: 'adopt' | 'food'; meals: number; offer: PetState; act: Act; close: () => void; done: (state: PetState) => void;
  } = $props();
  const { t, tr, format, settings } = display();
  const { wallet: current, refreshWallet } = useMessages();
  const known = untrack(() => offer);
  const what = untrack(() => item), count = untrack(() => meals);
  const cost = Number((what === 'adopt' ? known.prices.adopt : known.prices.packs.find(p => p.meals === count)?.orn ?? '0').replaceAll(',', ''));
  const wallet = $derived(petWallet(current()));
  let payment = $state.raw<PetPayment>();
  let stage = $state<'loading' | 'review' | 'paying' | 'settling' | 'late' | 'unknown'>('loading');
  let error = $state('');
  const say = (e: unknown) => typeof e === 'string' && /\s/.test(e) ? e : problem(e);

  async function prepare() {
    stage = 'loading';
    error = '';
    // The free shop accounts get it at once, with no payment.
    if (known.free) {
      try {
        const answer = await act({ kind: 'petorder', item: what, meals: count, tz: zone() });
        if (answer.state) { done(answer.state); return; }
      } catch (e) { error = say(e); }
      stage = 'review';
      return;
    }
    const account = wallet;
    error = payIssue(known, account, cost) ?? '';
    if (error || !account) { stage = 'review'; return; }
    try {
      const { order } = await act({ kind: 'petorder', item: what, meals: count, from: account.owner, seq: account.state.sequence, tz: zone() });
      if (!order) throw 'unavailable';
      payment = await reviewPet(account, order, cost);
    } catch (e) { error = say(e); }
    stage = 'review';
  }
  onMount(() => { void prepare(); });

  async function pay() {
    const paying = payment, account = wallet;
    if (stage !== 'review' || !paying) return;
    if (!stillCurrent(account, paying)) { payment = undefined; error = t('Wallet details changed. Review again.'); return; }
    stage = 'paying';
    error = '';
    try {
      const receipt = await account!.payments.submit(paying.owner, paying.review);
      if (!matches(paying, receipt)) throw t('Couldn’t match the receipt to this order. Check Activity before paying again.');
    } catch (e) {
      stage = 'unknown';
      error = typeof e === 'string' ? e : t('Result unknown. Check Activity before paying again.');
      return;
    } finally { void refreshWallet(); }
    stage = 'settling';
    // Asks every few seconds for two minutes; the Market keeps looking after that.
    for (let tries = 0; tries < 40; tries++) {
      try {
        const answer = await act({ kind: 'petpaid', id: paying.order.id });
        if (answer.order.status !== 'waiting') { done(answer.state); return; }
      } catch (e) {
        if (e === 'locked' || e === 'signed-out' || e === 'account-changed') return;
      }
      await new Promise(next => setTimeout(next, 3000));
    }
    stage = 'late';
  }
</script>

{#snippet foot()}
  {#if stage === 'review' && payment && !error}
    <button class="action primary" onclick={pay}>{format('Pay {0} ORN', ornText(payment.total))}</button>
    <button class="action" onclick={close}>{t('Cancel')}</button>
  {:else if stage === 'review' && error && !payment}
    <button class="action primary" onclick={prepare}>{t('Try again')}</button>
    <button class="action" onclick={close}>{t('Cancel')}</button>
  {:else if stage !== 'loading' && stage !== 'paying'}
    <button class="action primary" onclick={close}>{t('Close')}</button>
  {/if}
{/snippet}

<Modal title={stage === 'settling' || stage === 'late' ? t('Payment sent') : what === 'adopt' ? t('Adopt an Orien') : t('Buy food')}
  subtitle={stage === 'review' && payment ? t('Check the details, then confirm.') : undefined}
  {close} busy={stage === 'paying'} submit={stage === 'review' && payment ? pay : undefined} footer={foot}>
  <div class="hero" class:waiting={stage === 'settling'}>
    {#if what === 'adopt'}<Orien size={74}/>{/if}
    <strong>{new Intl.NumberFormat(settings.language).format(cost)}</strong><span>ORN</span>
  </div>
  <div class="lines">
    <div class="line">
      <span class="grow"><b>{what === 'adopt' ? t('An Orien egg') : count === 1 ? t('1 day of food') : format('{0} days of food', count)}</b>
        <small>{what === 'adopt' ? t('Includes 3 days of food') : format('{0} ORN a day', known.prices.meal)}</small></span>
    </div>
    {#if stage === 'review' && payment && wallet && !error}
      <dl>
        <div><dt>{t('To')}</dt><dd class="who" title={payment.review.to}>Orien Pets<code>{shortAddress(payment.review.to)}</code></dd></div>
        <div><dt>{t('From')}</dt><dd class="who" title={wallet.owner}>{wallet.name || t('Wallet')}<code>{settings.hidden || !wallet.balance ? shortAddress(wallet.owner) : ornText(wallet.balance) + ' ORN'}</code></dd></div>
        <div><dt>{t('Network fee')}</dt><dd>{format('{0} ORN', payment.review.fee)}</dd></div>
        <div class="total"><dt>{t('Total')}</dt><dd>{format('{0} ORN', payment.total)}</dd></div>
      </dl>
    {/if}
  </div>

  {#if stage === 'settling'}
    <p class="status" role="status"><span class="pulse" aria-hidden="true"></span>{t('Waiting for the network to show your payment. Usually under a minute; it counts even if you close this.')}</p>
  {:else if stage === 'late'}
    <p class="status" role="status">{t('The network hasn’t shown your payment yet. It counts as soon as it does. Don’t pay again.')}</p>
  {:else if stage === 'unknown'}
    <p class="alert" role="alert">{tr(error)}</p>
    <p class="fine">{t('Check Activity and any pending payments in Send before trying again.')}</p>
  {:else if error}
    <p class="alert" role="alert">{tr(error)}</p>
  {:else if payment && wallet}
    <p class="fine">{t('Orien Pets pays for your Orien’s thinking; what’s left goes back to the lucky wheel, Rays and invites. This payment can’t be reversed, but if it can’t be used, its ORN comes back.')}</p>
  {:else}
    <p class="status" role="status">{t('Loading…')}</p>
  {/if}
  {#if stage === 'paying'}<p class="status" role="status">{t('Waiting for confirmation. Don’t pay again.')}</p>{/if}
</Modal>

<style>
  .hero { display: flex; align-items: center; justify-content: center; gap: 9px; padding: 0; }
  .hero strong { font-size: 46px; font-weight: 600; letter-spacing: -.04em; line-height: 1.1; font-variant-numeric: tabular-nums; }
  .hero span { color: var(--dim); font-size: 15px; font-weight: 600; align-self: baseline; }
  .hero.waiting strong { animation: breathe 1.6s ease-in-out infinite; }
  @keyframes breathe { 50% { opacity: .55; } }
  /* Hairline rows run edge to edge across the dialog; text keeps the gutter. */
  .lines { margin: 2px -26px 0; border-top: 1px solid var(--divider); }
  .line { display: flex; align-items: center; gap: 12px; padding: 10px 26px; border-bottom: 1px solid var(--divider); }
  .grow { flex: 1; min-width: 0; display: grid; }
  .grow b { font-weight: 560; font-size: 13.5px; }
  .grow small { color: var(--dim); font-size: 11.5px; }
  dl { display: grid; margin: 0; padding: 0; }
  dl div { display: flex; justify-content: space-between; gap: 14px; padding: 9px 26px; border-bottom: 1px solid var(--divider); }
  dt { color: var(--dim); }
  dd { margin: 0; font-variant-numeric: tabular-nums; text-align: right; }
  .total dt, .total dd { color: var(--ink); font-weight: 620; }
  .who { display: flex; align-items: center; gap: 7px; min-width: 0; }
  .who code { font: 11.5px/1.4 ui-monospace, Menlo, monospace; color: var(--dim); }
  .alert, .status { padding: 11px 14px; border-radius: 12px; background: var(--surface); border: 1px solid var(--stroke); line-height: 1.5; color: var(--ink); }
  .status { display: flex; gap: 10px; align-items: flex-start; }
  .pulse { flex: none; width: 8px; height: 8px; margin-top: 7px; border-radius: 50%; background: var(--accent); animation: breathe 1.2s ease-in-out infinite; }
  .fine { color: var(--dim); font-size: 12.5px; line-height: 1.55; margin: 0; }
  @media (prefers-reduced-motion: reduce) { .hero.waiting strong, .pulse { animation: none; } }
</style>
