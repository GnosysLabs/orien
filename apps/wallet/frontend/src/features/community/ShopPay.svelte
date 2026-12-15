<script lang="ts">
  // Paying for shop items in ORN: the order is made first, naming this
  // wallet's next payment, then that payment goes to Orien Rays. The items
  // are given once the network shows it, usually within a minute; if the
  // app is closed by then, the Market gives them anyway.
  import { onMount, untrack } from 'svelte';
  import Modal from '../../components/Modal.svelte';
  import Ray from '../../components/Ray.svelte';
  import { ornText, shortAddress } from '../../components/format.ts';
  import { display } from '../../preferences.svelte.ts';
  import { problem, type Person, type ShopOrder } from '../../services/community.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Sample from '../looks/Sample.svelte';
  import { slotName, type Item } from '../looks/looks.ts';
  import { feed } from './feed.svelte.ts';
  import { matches, ornIssue, reviewOrder, stillCurrent, type ShopPayment } from './shopPay.ts';
  import type { Tip } from './tips.ts';

  // `payer` names the wallet that pays, where it isn't the Community's own
  // (an Orien's outfits, bought in Messages).
  let { items, gift, close, done, payer }: {
    items: (Item & { price: number })[]; gift?: Person; close: () => void; done: (order: ShopOrder) => void; payer?: Tip;
  } = $props();
  const { t, tr, format, lookName, settings } = display();
  const f = feed();
  const basket = untrack(() => items);
  const to = untrack(() => gift);
  const cost = basket.reduce((sum, item) => sum + item.price, 0);
  const wallet = $derived((payer ?? f.actions.tip)?.());
  let payment = $state.raw<ShopPayment>();
  let stage = $state<'loading' | 'review' | 'paying' | 'settling' | 'late' | 'unknown'>('loading');
  let error = $state('');
  const whole = $derived(new Intl.NumberFormat(settings.language));
  const say = (e: unknown) => typeof e === 'string' && /\s/.test(e) ? e : problem(e);

  async function prepare() {
    const account = wallet;
    stage = 'loading';
    error = ornIssue(f.shop, account, cost) ?? '';
    if (error || !account) { stage = 'review'; return; }
    try {
      const order = await f.orderInOrn(basket.map(item => item.id), to, account.owner, Number(account.state.sequence));
      payment = await reviewOrder(account, order, cost);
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
    } finally { f.client.refreshAfterTip?.(); }
    stage = 'settling';
    // Asks every few seconds for two minutes; the Market keeps looking after that.
    for (let tries = 0; tries < 40; tries++) {
      try {
        const order = await f.ornPaid(paying.order.id);
        if (order.status !== 'waiting') { done(order); return; }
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

<Modal title={stage === 'settling' || stage === 'late' ? t('Payment sent') : t('Pay with ORN')}
  subtitle={stage === 'review' && payment ? t('Check the details, then confirm.') : undefined}
  {close} busy={stage === 'paying'} submit={stage === 'review' && payment ? pay : undefined} footer={foot}>
  <div class="hero" class:waiting={stage === 'settling'}>
    <strong>{whole.format(cost)}</strong><span>ORN</span>
  </div>
  {#if to}
    {@const [before, after] = t('A gift for {0}').split('{0}')}
    <p class="for"><Avatar name={to.name} file={to.picture} look={to.look} load={f.picture} size={22}/>{before}<b>{to.name}</b>{after}</p>
  {/if}
  <!-- What it buys, then what it costs: one run of hairlines, edge to edge. -->
  <div class="lines">
    <ul class="items">
      {#each basket as item (item.id)}
        {@const given = stage !== 'loading' && (to ?? f.you)}
        <li>
          <span class="thumb">{#if item.outfit}<Sample {item} name="" orien={f.shop?.orien} size={30}/>
            {:else if given}<Sample {item} name={given.name} picture={given.picture} load={f.picture} size={30} text="Aa"/>{/if}</span>
          <span class="grow"><b>{lookName(item.label)}</b><small>{lookName(slotName[item.slot])}</small></span>
          <span class="price">{format('{0} ORN', item.price)}</span>
        </li>
      {/each}
    </ul>
    {#if stage === 'review' && payment && wallet && !error}
      <dl>
        <div><dt>{t('To')}</dt><dd class="who" title={payment.review.to}><Ray size={15}/>Orien Rays<code>{shortAddress(payment.review.to)}</code></dd></div>
        <div><dt>{t('From')}</dt><dd class="who" title={wallet.owner}>{wallet.name || t('Wallet')}<code>{settings.hidden || !wallet.balance ? shortAddress(wallet.owner) : ornText(wallet.balance) + ' ORN'}</code></dd></div>
        <div><dt>{t('Network fee')}</dt><dd>{format('{0} ORN', payment.review.fee)}</dd></div>
        <div class="total"><dt>{t('Total')}</dt><dd>{format('{0} ORN', payment.total)}</dd></div>
      </dl>
    {/if}
  </div>

  {#if stage === 'settling'}
    <p class="status" role="status"><span class="pulse" aria-hidden="true"></span>{t('Waiting for the network to show your payment. Usually under a minute; your items arrive even if you close this.')}</p>
  {:else if stage === 'late'}
    <p class="status" role="status">{t('The network hasn’t shown your payment yet. Your items arrive as soon as it does. Don’t pay again.')}</p>
  {:else if stage === 'unknown'}
    <p class="alert" role="alert">{tr(error)}</p>
    <p class="fine">{t('Check Activity and any pending payments in Send before trying again.')}</p>
  {:else if error}
    <p class="alert" role="alert">{tr(error)}</p>
  {:else if payment && wallet}
    <p class="fine">{t('Orien Rays is the wallet that pays Rays cash outs. This payment can’t be reversed, but if an item can’t be given, its ORN comes back.')}</p>
  {:else}
    <p class="status" role="status">{t('Loading…')}</p>
  {/if}
  {#if stage === 'paying'}<p class="status" role="status">{t('Waiting for confirmation. Don’t pay again.')}</p>{/if}
</Modal>

<style>
  .hero { display: flex; align-items: baseline; justify-content: center; gap: 9px; padding: 0; }
  .hero strong { font-size: 46px; font-weight: 600; letter-spacing: -.04em; line-height: 1.1; font-variant-numeric: tabular-nums; }
  .hero span { color: var(--dim); font-size: 15px; font-weight: 600; }
  .hero.waiting strong { animation: breathe 1.6s ease-in-out infinite; }
  @keyframes breathe { 50% { opacity: .55; } }
  .for { display: flex; align-items: center; justify-content: center; gap: 8px; margin: -4px 0 0; color: var(--dim); font-size: 13px; }
  .for b { color: var(--ink); font-weight: 560; }
  /* Hairline rows run edge to edge across the dialog; text keeps the gutter. */
  .lines { margin: 2px -26px 0; border-top: 1px solid var(--divider); }
  .items { list-style: none; margin: 0; padding: 0; }
  .items li { display: flex; align-items: center; gap: 12px; padding: 10px 26px; border-bottom: 1px solid var(--divider); min-width: 0; }
  .thumb { width: 58px; height: 34px; display: flex; align-items: center; overflow: hidden; flex: none; }
  .grow { flex: 1; min-width: 0; display: grid; }
  .grow b { font-weight: 560; font-size: 13.5px; }
  .grow small { color: var(--dim); font-size: 11.5px; }
  .price { font-variant-numeric: tabular-nums; color: var(--quiet); font-size: 13px; }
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
