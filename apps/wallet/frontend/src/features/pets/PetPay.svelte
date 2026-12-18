<script lang="ts">
  // Paying for an Orien or its food, with Rays or ORN, as in the Rays shop:
  // one Ray for each ORN. Rays are taken at once. In ORN, the order is made
  // first, naming this wallet's next payment, then that payment goes to
  // Orien Pets. The egg hatches (or the pantry fills) once the network shows
  // it, usually within a minute; if the app is closed by then, the Market
  // does it anyway.
  import { onMount, untrack } from 'svelte';
  import Mark from '../../components/Mark.svelte';
  import Modal from '../../components/Modal.svelte';
  import Ray from '../../components/Ray.svelte';
  import { ornText, shortAddress } from '../../components/format.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Act } from '../../services/messages.ts';
  import { zone, type PetState } from '../../services/pets.ts';
  import { problem } from '../messages/model.ts';
  import { useMessages } from '../messages/mailbox.svelte.ts';
  import Orien from './Orien.svelte';
  import { matches, payIssue, petWallet, raysCost, raysShort, reviewPet, stillCurrent, type PetPayment } from './pay.ts';

  let { item, meals, offer, act, close, done }: {
    item: 'adopt' | 'food'; meals: number; offer: PetState; act: Act; close: () => void; done: (state: PetState, rays?: boolean) => void;
  } = $props();
  const { t, tr, format, join, settings } = display();
  const { wallet: current, refreshWallet } = useMessages();
  const known = untrack(() => offer);
  const what = untrack(() => item), count = untrack(() => meals);
  const cost = Number((what === 'adopt' ? known.prices.adopt : known.prices.packs.find(p => p.meals === count)?.orn ?? '0').replaceAll(',', ''));
  // Paying with Rays, where the Market takes them: settled ones only.
  const rayCost = raysCost(known, what, count);
  const short = rayCost === undefined ? 0 : raysShort(known, rayCost);
  const blocked = !!known.rays?.reason;
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));
  const wallet = $derived(petWallet(current()));
  const ornOff = $derived(payIssue(known, wallet, cost));
  let method = $state<'rays' | 'orn' | null>(null);
  // Rays unless they can't pay and ORN can, as in the shop.
  const payWith = $derived(rayCost === undefined || known.free ? 'orn' : method ?? ((short || blocked) && !ornOff ? 'orn' : 'rays'));
  const raysOff = $derived(rayCost !== undefined && (blocked || short > 0));
  let payment = $state.raw<PetPayment>();
  let stage = $state<'loading' | 'review' | 'paying' | 'settling' | 'late' | 'unknown'>('review');
  let error = $state('');
  let asked = false;
  const say = (e: unknown) => typeof e === 'string' && /\s/.test(e) ? e : problem(e);
  const raysText = (n: number) => n === 1 ? t('1 Ray') : format('{0} Rays', numbers.format(n));

  /** The ORN order, made once ORN is the way to pay. */
  async function prepare() {
    asked = true;
    stage = 'loading';
    error = '';
    payment = undefined;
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

  // The free shop accounts get it at once, with no payment.
  async function free() {
    stage = 'loading';
    error = '';
    try {
      const answer = await act({ kind: 'petorder', item: what, meals: count, tz: zone() });
      if (answer.state) { done(answer.state); return; }
    } catch (e) { error = say(e); }
    stage = 'review';
  }
  onMount(() => { if (known.free) void free(); });
  $effect(() => { if (payWith === 'orn' && !known.free && !asked) untrack(() => void prepare()); });

  function choose(next: 'rays' | 'orn') {
    if (stage !== 'review' && stage !== 'loading') return;
    method = next;
    if (next === 'rays') error = '';
    else if (!payment && asked && stage === 'review') void prepare();
  }

  async function payRays() {
    if (stage !== 'review' || raysOff) return;
    stage = 'paying';
    error = '';
    try {
      const answer = await act({ kind: 'petorder', item: what, meals: count, rays: true, tz: zone() });
      if (answer.state) { done(answer.state, true); return; }
      throw 'unavailable';
    } catch (e) { error = say(e); }
    stage = 'review';
  }

  async function pay() {
    if (payWith === 'rays') return payRays();
    const paying = payment, account = wallet;
    if (stage !== 'review' || !paying) return;
    if (!stillCurrent(account, paying)) { payment = undefined; asked = false; error = t('Wallet details changed. Review again.'); return; }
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

  const ready = $derived(stage === 'review' && (payWith === 'rays' ? !raysOff : !!payment && !error));
  const choosing = $derived(rayCost !== undefined && !known.free && (stage === 'review' || stage === 'loading'));
</script>

{#snippet foot()}
  {#if ready}
    <button class="action primary" onclick={pay}>{payWith === 'rays' ? (rayCost === 1 ? t('Pay 1 Ray') : format('Pay {0} Rays', numbers.format(rayCost ?? 0)))
      : format('Pay {0} ORN', ornText(payment!.total))}</button>
    <button class="action" onclick={close}>{t('Cancel')}</button>
  {:else if stage === 'review' && payWith === 'orn' && error && !payment}
    <button class="action primary" onclick={prepare}>{t('Try again')}</button>
    <button class="action" onclick={close}>{t('Cancel')}</button>
  {:else if stage === 'review' && payWith === 'rays'}
    <button class="action primary" onclick={close}>{t('Cancel')}</button>
  {:else if stage !== 'loading' && stage !== 'paying'}
    <button class="action primary" onclick={close}>{t('Close')}</button>
  {/if}
{/snippet}

<Modal title={stage === 'settling' || stage === 'late' ? t('Payment sent') : what === 'adopt' ? t('Adopt an Orien') : t('Buy food')}
  subtitle={ready ? t('Check the details, then confirm.') : undefined}
  {close} busy={stage === 'paying'} submit={ready ? pay : undefined} footer={foot}>
  <div class="hero" class:waiting={stage === 'settling'}>
    {#if what === 'adopt'}<Orien size={74}/>{/if}
    <strong>{numbers.format(payWith === 'rays' ? rayCost ?? 0 : cost)} <span>{payWith === 'rays' ? (rayCost === 1 ? 'Ray' : 'Rays') : 'ORN'}</span></strong>
  </div>
  <div class="lines">
    <div class="line">
      <span class="grow"><b>{what === 'adopt' ? t('An Orien egg') : count === 1 ? t('1 day of food') : format('{0} days of food', count)}</b>
        <small>{what === 'adopt' ? t('Includes 3 days of food') : payWith === 'rays' && known.prices.rays
          ? (known.prices.rays.meal === 1 ? t('1 Ray a day') : format('{0} Rays a day', known.prices.rays.meal))
          : format('{0} ORN a day', known.prices.meal)}</small></span>
    </div>
    {#if choosing}
      <div class="pay" role="radiogroup" aria-label={t('Pay with')}>
        <button role="radio" aria-checked={payWith === 'rays'} onclick={() => choose('rays')}>
          <Ray size={18}/>
          <span><b>{raysText(rayCost ?? 0)}</b><small class:off={raysOff}>{blocked ? t('Can’t use Rays now')
            : short ? format('{0} more needed', short) : format('{0} ready', numbers.format(known.rays?.balance ?? 0))}</small></span>
        </button>
        <button role="radio" aria-checked={payWith === 'orn'} onclick={() => choose('orn')}>
          <Mark size={18}/>
          <span><b>{format('{0} ORN', numbers.format(cost))}</b><small class:off={!!ornOff}>{ornOff ? t('Not available')
            : wallet?.name ? format('from {0}', wallet.name) : t('from this wallet')}</small></span>
        </button>
      </div>
    {/if}
    {#if payWith === 'orn' && stage === 'review' && payment && wallet && !error}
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
  {:else if payWith === 'rays' && stage !== 'loading'}
    {#if error}<p class="alert" role="alert">{tr(error)}</p>
    {:else if blocked}<p class="alert" role="alert">{format('To use Rays: {0}.', tr(known.rays?.reason ?? ''))}</p>
    {:else if short}<p class="alert" role="alert">{join(format('You need {0} more ready Rays.', short),
      !!known.rays?.on_hold && t('New Rays are ready 3 days after you earn them.'), !ornOff && t('Or pay with ORN.'))}</p>
    {:else}<p class="fine">{format('{0} Rays left after.', numbers.format((known.rays?.balance ?? 0) - (rayCost ?? 0)))}</p>{/if}
  {:else if error}
    <p class="alert" role="alert">{tr(error)}</p>
  {:else if payment && wallet}
    <p class="fine">{t('This payment goes to Orien Pets and can’t be reversed. Unused amounts of 0.001 ORN or more are refunded to your wallet.')}</p>
  {:else if stage === 'loading' || payWith === 'orn'}
    <p class="status" role="status">{t('Loading…')}</p>
  {/if}
  {#if stage === 'paying'}<p class="status" role="status">{t(payWith === 'rays' ? 'Loading…' : 'Waiting for confirmation. Don’t pay again.')}</p>{/if}
</Modal>

<style>
  .hero { display: flex; align-items: center; justify-content: center; gap: 9px; padding: 0; }
  .hero strong { white-space: nowrap; font-size: 46px; font-weight: 600; letter-spacing: -.04em; line-height: 1.1; font-variant-numeric: tabular-nums; }
  .hero strong span { color: var(--dim); font-size: 15px; letter-spacing: normal; }
  .hero.waiting strong { animation: breathe 1.6s ease-in-out infinite; }
  @keyframes breathe { 50% { opacity: .55; } }
  /* Hairline rows run edge to edge across the dialog; text keeps the gutter. */
  .lines { margin: 2px -26px 0; border-top: 1px solid var(--divider); }
  .line { display: flex; align-items: center; gap: 12px; padding: 10px 26px; border-bottom: 1px solid var(--divider); }
  .grow { flex: 1; min-width: 0; display: grid; }
  .grow b { font-weight: 560; font-size: 13.5px; }
  .grow small { color: var(--dim); font-size: 11.5px; }
  /* Pay with: two halves split by a hairline, the chosen one underlined like a tab, as in the shop. */
  .pay { display: grid; grid-template-columns: 1fr 1fr; border-bottom: 1px solid var(--divider); }
  .pay button { display: flex; align-items: center; gap: 10px; padding: 11px 26px; text-align: left; color: var(--quiet);
    box-shadow: inset 0 -2px 0 transparent; min-width: 0; }
  .pay button + button { border-left: 1px solid var(--divider); }
  .pay button:hover { background: color-mix(in oklab, var(--surface) 55%, transparent); }
  .pay button[aria-checked=true] { color: var(--ink); background: color-mix(in oklab, var(--accent) 7%, transparent); box-shadow: inset 0 -2px 0 var(--accent); }
  .pay span { display: grid; min-width: 0; }
  .pay b { font-size: 14px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .pay small { font-size: 11.5px; color: var(--dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .pay small.off { color: var(--quiet); opacity: .75; }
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
