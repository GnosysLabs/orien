<script lang="ts">
  import AddressText from '../activity/AddressText.svelte';
  import Loading from '../../components/Loading.svelte';
  import Minus from '@lucide/svelte/icons/minus';
  import Plus from '@lucide/svelte/icons/plus';
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { orn } from '../../services/explorer.ts';
  import { chatKey, type Act, type EnvelopeConfig, type ThreadRow } from '../../services/messages.ts';
  import { useMessages } from './mailbox.svelte.ts';
  import { giftTotal, problem, toUnits, validConfig } from './model.ts';
  import { canFund, currentEnvelope, matchesReceipt, reviewEnvelope, type Order } from './envelope.ts';

  let { active, owner, viewer, config, update, act, busy, run, close, changed, amount = $bindable('10'), count = $bindable('5') }: {
    active: ThreadRow; owner: string; viewer: number; config: EnvelopeConfig; update: (config: EnvelopeConfig) => void; act: Act; busy: boolean;
    run: (fn: () => Promise<void>) => void; close: () => void; changed: () => Promise<void>; amount?: string; count?: string;
  } = $props();
  const { t, settings } = display();
  const { mailbox, wallet, refreshWallet } = useMessages();
  const target = untrack(() => ({ chat: active.chat, name: active.name, viewer, owner }));
  const key = chatKey(target.chat);
  const room = target.chat.kind === 'room';
  const pending = $derived(mailbox.envelopes[key]);
  const current = $derived(wallet());
  const locked = $derived(busy || mailbox.funding);
  const valid = $derived(!active.blocked && viewer === target.viewer && mailbox.viewer === viewer &&
    owner === target.owner && owner === current.snapshot.overview.address && key === chatKey(active.chat));
  const shares = $derived(room ? /^\d{1,3}$/.test(count) ? Number(count) : 0 : 1);
  const funding = $derived(giftTotal(amount, shares, config));
  let order = $state.raw<Order>();
  let error = $state('');
  let uncertain = $state(false);

  // The stepper moves the count by one, kept within 1 and the most shares allowed.
  const most = $derived(Math.max(1, config.max_shares));
  function nudge(delta: number) {
    const next = Math.min(most, Math.max(1, (shares || (delta > 0 ? 0 : 2)) + delta));
    count = String(next);
    error = '';
  }

  function edit() { order = undefined; error = ''; }
  async function review() {
    if (!valid || !current.payments || !funding || pending || mailbox.funding) return;
    error = '';
    try { order = await reviewEnvelope(current.snapshot, current.payments, target.chat, config, amount, shares); }
    catch (e) { error = e === 'invalid' || typeof e !== 'string' ? problem(e) : e; }
  }

  async function announce() {
    const gift = mailbox.envelopes[key];
    if (!valid || !gift || gift.from !== target.owner) return;
    await act(gift);
    delete mailbox.envelopes[key];
    close();
    await changed();
  }

  async function send() {
    const approved = order;
    if (!approved || !valid || pending || mailbox.funding || uncertain) return;
    mailbox.funding = true;
    error = '';
    try {
      const fresh = await act({ kind: 'config' });
      const { payments, snapshot } = wallet();
      if (!valid || !payments || !currentEnvelope(approved, snapshot, fresh)) {
        order = undefined;
        if (fresh) update(fresh);
        error = t('Wallet or envelope details changed. Review again.');
        return;
      }
      order = undefined;
      try {
        const receipt = await payments.submit(target.owner, approved.review);
        if (!matchesReceipt(approved, receipt)) {
          uncertain = true;
          error = t('Check Activity before sending again.');
          return;
        }
        if (mailbox.viewer !== target.viewer) return;
        mailbox.envelopes[key] = approved.gift;
      } catch (e) {
        uncertain = typeof e !== 'string' || /check activity|pending|unknown|unconfirmed/i.test(e);
        error = typeof e === 'string' && e !== 'unconfirmed' ? e : t('Check Activity before sending again.');
        return;
      } finally {
        void refreshWallet();
      }
      await announce();
    } finally { mailbox.funding = false; }
  }
</script>

{#if pending}
  <header class="head"><h2>{t('Payment sent')}</h2><p>{orn(pending.orn)} ORN · {target.name}</p></header>
  {#if locked}
    <div class="row"><Loading/></div>
  {:else}
    <div class="row"><p class="alert" role="alert">{t('Payment sent. Retry posting the envelope to chat.')}</p></div>
    <div class="foot">
      <button class="action" onclick={close}>{t('Close')}</button>
      <button class="action primary" disabled={!valid} onclick={() => run(announce)}>{t('Retry chat update')}</button>
    </div>
  {/if}
{:else if uncertain}
  <header class="head"><h2>{t('Red envelope')}</h2><p>{target.name}</p></header>
  <div class="row"><p class="alert" role="alert">{error}</p></div>
  <div class="foot single"><button class="action" onclick={close}>{t('Close')}</button></div>
{:else if settings.hidden || !validConfig(config) || !current.payments || !canFund(current.snapshot, config.address)}
  <header class="head"><h2>{t('Red envelope')}</h2><p>{target.name}</p></header>
  <div class="row">
    <p class="alert" role="alert">
      {#if settings.hidden}{t('Show balance')}
      {:else if current.snapshot.payment?.pending}{t('Pending')} · {t('Resume payment')}
      {:else if current.snapshot.payment?.blocked}{current.snapshot.payment.blocked}
      {:else if current.snapshot.payment?.approval === 'unavailable'}{t('Sending ORN isn’t available in this build.')}
      {:else}{t("Red envelopes aren't available right now.")}{/if}
    </p>
  </div>
  <div class="foot single"><button class="action" onclick={close}>{t('Close')}</button></div>
{:else if order}
  <header class="head"><h2>{t('Review payment')}</h2><p>{target.name}</p></header>
  <div class="row pair"><span>{t('From')}</span><AddressText address={target.owner}/></div>
  <div class="row pair"><span>{t('To')}</span><AddressText address={order.review.to}/></div>
  <div class="row pair"><span>{t('Red envelope')}</span><b>{orn(order.gift.orn)} ORN</b></div>
  {#if room}<div class="row pair"><span>{t('How many people can open it')}</span><b>{order.gift.shares}</b></div>{/if}
  {#if order.allowance !== '0'}
    <div class="row pair"><span>{t('Payout allowance')}</span><b>{order.allowance} ORN</b></div>
    <div class="row pair"><span>{t('Amount')}</span><b>{order.review.amount} ORN</b></div>
  {/if}
  <div class="row pair"><span>{t('Network fee')}</span><b>{order.review.fee} ORN</b></div>
  <div class="row pair total"><span>{t('Total')}</span><b>{order.total} ORN</b></div>
  {#if error}<div class="row"><p class="alert" role="alert">{error}</p></div>{/if}
  <div class="foot">
    <button class="action" disabled={locked} onclick={edit}>{t('Edit')}</button>
    <button class="action primary" disabled={locked || !valid} onclick={() => run(send)}>{t('Send')}</button>
  </div>
{:else if mailbox.funding}
  <header class="head"><h2>{t('Send a red envelope')}</h2><p>{target.name}</p></header>
  <div class="row"><Loading/></div>
{:else}
  <header class="head"><h2>{t('Send a red envelope')}</h2><p>{target.name}</p></header>
  <div class="row">
    <label class="label" for="envelope-amount">{t('ORN in all')}</label>
    <div class="field" class:locked>
      <input class="amount" id="envelope-amount" inputmode="decimal" autocomplete="off" maxlength="20" bind:value={amount} disabled={locked} oninput={() => error = ''}/>
      <span aria-hidden="true">ORN</span>
    </div>
    <div class="strip presets">
      {#each ['5', '10', '50'] as value}
        <button disabled={locked} aria-pressed={toUnits(amount) === toUnits(value)}
          onclick={() => { amount = value; error = ''; }}>{value} ORN</button>
      {/each}
    </div>
  </div>
  {#if room}
    <div class="row">
      <label class="label" for="envelope-count">{t('How many people can open it')}</label>
      <div class="strip stepper">
        <button aria-label="−" disabled={locked || (shares > 0 && shares <= 1)} onclick={() => nudge(-1)}><Minus size={15}/></button>
        <input class="count" id="envelope-count" inputmode="numeric" autocomplete="off" maxlength="3" bind:value={count} disabled={locked} oninput={() => error = ''}/>
        <button aria-label="+" disabled={locked || shares >= most} onclick={() => nudge(1)}><Plus size={15}/></button>
      </div>
    </div>
  {/if}
  <div class="row">
    {#if config.hours === 24}<p class="note">{t("Others can open it until it's all gone or a day has passed. Whatever's left then comes back to you.")}</p>
    {:else}<p class="note">{config.hours} h</p>{/if}
    {#if config.allowance_per_mille === 1}
      <p class="note">{t("A little extra, 0.1%, covers the network's fees for paying it out; what isn't used comes back too.")}</p>
    {:else if config.allowance_per_mille > 0}
      <p class="note">+{config.allowance_per_mille / 10}% {t('Fee')}</p>
    {/if}
    {#if !funding}
      <p class="note" role="status">{t('Minimum')} {orn(config.min_orn)} ORN · {t('Each share')} ≥ {orn(config.min_share)} ORN{room ? ' · 1–' + config.max_shares : ''}</p>
    {/if}
  </div>
  {#if error}<div class="row"><p class="alert" role="alert">{error}</p></div>{/if}
  <div class="foot">
    <button class="action" disabled={locked} onclick={close}>{t('Cancel')}</button>
    <button class="action primary" disabled={locked || !funding || !valid} onclick={() => run(review)}>{t('Review payment')}</button>
  </div>
{/if}

<style>
  /* The amount: one tall field with the unit set inside it on the right. */
  .field { display: flex; align-items: center; height: 52px; border: 1px solid var(--stroke); border-radius: 10px; background: var(--surface); }
  .field:focus-within { border-color: var(--accent); }
  .field.locked { opacity: .6; }
  /* .amount/.count lift these over the dialog's general input style. */
  .field input.amount { flex: 1; min-width: 0; height: 100%; padding: 0 0 0 16px; border: 0; border-radius: 10px 0 0 10px; background: none; color: var(--ink);
    font: inherit; font-size: 22px; font-weight: 600; letter-spacing: -.02em; font-variant-numeric: tabular-nums; outline: none; }
  .field span { padding: 0 16px 0 10px; color: var(--dim); font-size: 14px; font-weight: 540; letter-spacing: .02em; }

  /* Presets and the people stepper: one outlined strip split by hairlines. */
  .strip { display: grid; border: 1px solid var(--stroke); border-radius: 10px; overflow: hidden; }
  .strip > * + * { border-left: 1px solid var(--stroke); }
  .strip button { font: inherit; font-weight: 540; min-height: 38px; padding: 0 8px; border: 0; border-radius: 0; background: none; color: var(--quiet);
    font-variant-numeric: tabular-nums; display: grid; place-items: center; }
  .strip button:enabled:hover { background: var(--selected); color: var(--ink); }
  .strip button:disabled { opacity: .4; }
  .presets { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .presets button[aria-pressed=true] { background: var(--selected); color: var(--ink); opacity: 1; }
  .stepper { grid-template-columns: 46px minmax(0, 1fr) 46px; height: 42px; }
  .stepper button { min-height: 0; padding: 0; }
  .stepper input.count { min-width: 0; width: 100%; height: 100%; padding: 0; border: 0; border-radius: 0; background: none; color: var(--ink);
    font: inherit; font-size: 15px; font-weight: 600; text-align: center; font-variant-numeric: tabular-nums; outline: none; }
  .stepper input.count:focus-visible { background: var(--selected); }
  .foot.single { grid-template-columns: minmax(0, 1fr); }
</style>
