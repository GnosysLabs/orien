<script lang="ts">
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { orn } from '../../services/explorer.ts';
  import { chatKey, type Act, type EnvelopeConfig, type ThreadRow } from '../../services/messages.ts';
  import { useMessages } from './mailbox.svelte.ts';
  import { giftTotal, problem, toUnits, validConfig } from './model.ts';
  import { canFund, currentEnvelope, matchesReceipt, reviewEnvelope, type Order } from './envelope.ts';

  let { active, owner, viewer, config, update, act, busy, run, close, changed }: {
    active: ThreadRow; owner: string; viewer: number; config: EnvelopeConfig; update: (config: EnvelopeConfig) => void; act: Act; busy: boolean;
    run: (fn: () => Promise<void>) => void; close: () => void; changed: () => Promise<void>;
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
  let amount = $state('10');
  let count = $state('5');
  const shares = $derived(room ? /^\d{1,3}$/.test(count) ? Number(count) : 0 : 1);
  const funding = $derived(giftTotal(amount, shares, config));
  let order = $state.raw<Order>();
  let error = $state('');
  let uncertain = $state(false);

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
        const receipt = await payments.submit(target.owner, approved.review, null, false);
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
  <p role="status">{orn(pending.orn)} ORN · {target.name}</p>
  {#if !locked}
    <p role="alert">{t('Payment sent. Retry posting the envelope to chat.')}</p>
    <button class="action primary" disabled={!valid} onclick={() => run(announce)}>{t('Retry chat update')}</button>
  {/if}
{:else if uncertain}
  <p role="alert">{error}</p>
  <button class="action" onclick={close}>{t('Close')}</button>
{:else if settings.hidden || !validConfig(config) || !current.payments || !canFund(current.snapshot, config.address)}
  <p role="alert">
    {#if settings.hidden}{t('Show balance')}
    {:else if current.snapshot.payment?.pending}{t('Pending')} · {t('Resume payment')}
    {:else if current.snapshot.payment?.blocked}{current.snapshot.payment.blocked}
    {:else if current.snapshot.payment?.approval === 'unavailable'}{t('Sending ORN isn’t available in this build.')}
    {:else}{t("Red envelopes aren't available right now.")}{/if}
  </p>
{:else if order}
  <div class="review">
    <div><span>{t('From')}</span><code>{target.owner}</code></div>
    <div><span>{t('To')}</span><code>{order.review.to}</code></div>
    <div><span>{t('Red envelope')}</span><b>{orn(order.gift.orn)} ORN</b></div>
    {#if order.allowance !== '0'}
      <div><span>{t('Payout allowance')}</span><b>{order.allowance} ORN</b></div>
      <div class="subtotal"><span>{t('Amount')}</span><b>{order.review.amount} ORN</b></div>
    {/if}
    <div><span>{t('Network fee')}</span><b>{order.review.fee} ORN</b></div>
    <div class="total"><span>{t('Total')}</span><b>{order.total} ORN</b></div>
    {#if room}<small>{t('How many people can open it')} · {order.gift.shares}</small>{/if}
  </div>
  <div class="buttons">
    <button class="action" disabled={locked} onclick={edit}>{t('Edit')}</button>
    <button class="action primary" disabled={locked || !valid} onclick={() => run(send)}>{t('Send')}</button>
  </div>
{:else if mailbox.funding}
  <p role="status">{t('Sending…')}</p>
{:else}
  <div class="choices">
    {#each ['5', '10', '50'] as value}
      <button disabled={locked} aria-pressed={toUnits(amount) === toUnits(value)}
        onclick={() => { amount = value; error = ''; }}>{value} ORN</button>
    {/each}
  </div>
  <label>{t('ORN in all')}
    <input inputmode="decimal" autocomplete="off" maxlength="20" bind:value={amount} disabled={locked} oninput={() => error = ''}/>
  </label>
  {#if room}
    <label>{t('How many people can open it')}
      <input inputmode="numeric" autocomplete="off" maxlength="3" bind:value={count} disabled={locked} oninput={() => error = ''}/>
    </label>
  {/if}
  {#if !funding}
    <small role="status">{t('Minimum')} {orn(config.min_orn)} ORN · {t('Each share')} ≥ {orn(config.min_share)} ORN{room ? ' · 1–' + config.max_shares : ''}</small>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
  <div class="buttons">
    <button class="action" disabled={locked} onclick={close}>{t('Cancel')}</button>
    <button class="action primary" disabled={locked || !funding || !valid} onclick={() => run(review)}>{t('Review payment')}</button>
  </div>
{/if}

<style>
  .choices, .buttons { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
  .buttons { grid-template-columns: minmax(0, 1fr) minmax(0, 1.25fr); margin-top: 6px; }
  .choices button, .buttons button { font: inherit; font-weight: 540; min-height: 38px; padding: 7px; border: 1px solid var(--stroke); border-radius: 9px; }
  .choices button:hover, .choices button[aria-pressed=true] { background: var(--selected); }
  .choices button[aria-pressed=true] { border-color: var(--accent); }
  label { display: grid; gap: 6px; font-weight: 510; color: var(--quiet); }
  label input { min-height: 38px; font-variant-numeric: tabular-nums; }
  .review { display: grid; gap: 9px; font-variant-numeric: tabular-nums; }
  .review div { display: flex; justify-content: space-between; gap: 12px; color: var(--dim); }
  .review b, code { color: var(--ink); font-weight: 510; }
  .review .subtotal, .review .total { border-top: 1px solid var(--stroke); padding-top: 11px; color: var(--ink); }
  code { width: 74%; overflow-wrap: anywhere; font-size: 11px; user-select: text; -webkit-user-select: text; }
</style>
