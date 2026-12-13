<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { orn } from '../../services/explorer.ts';
  import type { Act, Action, Envelope, EnvelopeConfig, Messenger, ThreadRow, Wheel } from '../../services/messages.ts';
  import { giftTotal, toUnits, type Panel } from './model.ts';

  let { panel, act, active, owner, client, run, busy, close, changed, viewer }: {
    panel: Panel; act: Act; active: ThreadRow; owner: string; client: Messenger; viewer: number | null;
    run: (fn: () => Promise<void>) => void; busy: boolean; close: () => void; changed: () => Promise<void>;
  } = $props();
  const { t, settings } = display();
  let config = $state.raw<EnvelopeConfig>();
  let wheel = $state.raw<Wheel>();
  let envelope = $state.raw<Envelope>();
  let recipient = $state('');
  let angle = $state(0);
  let amount = $state('10');
  let shares = $state(untrack(() => active.chat.kind === 'room' ? 5 : 1));
  const units = $derived(toUnits(amount));
  const total = $derived(config && giftTotal(amount, shares, config));
  let pending = $state.raw<Action>();
  let confirmed = $state(false);

  onMount(() => {
    const target = panel;
    if (!viewer) return;
    run(async () => {
      if (target.kind === 'gift') config = await act({ kind: 'config' });
      if (target.kind === 'wheel') wheel = await act({ kind: 'wheel' });
      if (target.kind === 'envelope') envelope = await act({ kind: 'envelope', id: target.id });
    });
  });
  async function spin() {
    const result = await act({ kind: 'spin' });
    const prize = result.spins.at(-1);
    if (prize) angle += 1440 + (360 - angle % 360) - 360 * prize.slot / result.prizes.length;
    wheel = result;
    await changed();
  }
  async function claim() {
    if (!envelope) return;
    const result = await act({ kind: 'claim', id: envelope.id, wallet: owner });
    envelope = result.envelope;
    recipient = result.wallet;
    await changed();
  }
  // A failed server acknowledgement can retry ONLY the announcement.
  // The signer owns confirmation and must never be called for that retry.
  async function fund() {
    if (!pending) {
      if (!client.fundEnvelope || !confirmed) return;
      if (panel.kind === 'gift' && config?.address && total && units) {
        const { seq } = await client.fundEnvelope({ from: owner, to: config.address, units: total, reason: t('Red envelope') });
        pending = { kind: 'gift', chat: active.chat, from: owner, seq, orn: units, shares };
      } else return;
    }
    await act(pending);
    close();
    await changed();
  }
</script>

{#if !viewer}
  <p>Sign in to Orien Network to continue.</p>
{:else if panel.kind === 'wheel' && wheel}
  <h3>{t('Lucky wheel')}</h3>
  <div class="wheel" aria-hidden="true">
    <div class="disc" style:transform={'rotate(' + angle + 'deg)'}>
      {#each wheel.prizes as prize, i}
        <span style:transform={'rotate(' + i * 360 / wheel.prizes.length + 'deg)'}>{prize.orn}</span>
      {/each}
    </div>
  </div>
  <strong>{wheel.spins_left} {wheel.spins_left === 1 ? 'spin' : 'spins'} left · {wheel.hours} hours mined</strong>
  <small>{wheel.tiers.map(tier => tier.hours + 'h → ' + tier.spins).join(' · ')}</small>
  {#each wheel.spins as result}
    <p>+{result.orn} ORN · {result.status} · {result.wallet}</p>
  {/each}
  {#if wheel.reason}<p>{wheel.reason}</p>{/if}
  <small>Resets {new Date(wheel.next * 1000).toLocaleString(settings.language)}</small>
  <button class="action primary" disabled={busy || !wheel.can_spin} onclick={() => run(spin)}>Spin</button>
{:else if panel.kind === 'envelope' && envelope}
  <h3>🧧 {t('Red envelope')} · {envelope.sender.name}</h3>
  <strong>{orn(envelope.orn)} ORN · {envelope.shares - envelope.left}/{envelope.shares} opened</strong>
  <small>{envelope.state}{envelope.expires ? ' · ' + new Date(envelope.expires * 1000).toLocaleString(settings.language) : ''}</small>
  {#if envelope.mine != null}
    <p>You got {orn(envelope.mine)} ORN {recipient ? '· ' + recipient : ''}</p>
  {:else if !envelope.yours && envelope.state === 'open' && envelope.left > 0}
    <p>Goes to the current wallet if linked, or your linked payout wallet.</p>
    <button class="action primary" disabled={busy} onclick={() => run(claim)}>{t('Open')}</button>
  {/if}
  {#each envelope.claims as claim}
    <div class="line">{claim.luckiest ? '👑' : ''} {claim.name} · {orn(claim.orn)} ORN</div>
  {/each}
{:else if panel.kind === 'gift' && config}
  {#if pending}
    <p role="alert">Payment sent. The chat update is unconfirmed. Do not pay again.</p>
    <button class="action primary" disabled={busy} onclick={() => run(fund)}>Retry chat update</button>
  {:else}
    <h3>🧧 {t('Red envelope')} · {active.name}</h3>
    <label>{t('Amount')} · ORN<input bind:value={amount} inputmode="decimal" disabled={busy} oninput={() => confirmed = false}/></label>
    {#if active.chat.kind === 'room'}
      <label>Shares<input type="number" min="1" max={config.max_shares} bind:value={shares} disabled={busy} oninput={() => confirmed = false}/></label>
    {/if}
    <small>Minimum {orn(config.min_orn)} ORN · {orn(config.min_share)} ORN per share · expires after {config.hours} hours.</small>
    {#if total}<strong>{orn(total)} ORN including the payout allowance, plus network fee.</strong>{/if}
    <small>{t('To')} · {config.address ?? t('Not available')}</small>
    {#if client.fundEnvelope}
      <small>{t('From')} · {owner}</small>
      <p>Payments can’t be undone. Check the address and amount before confirming.</p>
      <button class="action primary" disabled={busy || !total || !config.address}
        onclick={() => { if (confirmed) run(fund); else confirmed = true; }}>{confirmed ? 'Send envelope' : 'Review envelope'}</button>
    {:else}
      <p>Use Wallet 1.x to send this envelope.</p>
      <button class="action primary" disabled={busy} onclick={() => run(async () => { await act({ kind: 'wallet' }); })}>Open Wallet 1.x</button>
    {/if}
  {/if}
{/if}

<style>
  .wheel { position: relative; margin: 3px auto; padding: 7px; }
  .wheel::before { position: absolute; content: '▼'; z-index: 1; color: var(--ink); top: -7px; left: calc(50% - 7px); }
  .disc { position: relative; width: 190px; height: 190px; background: radial-gradient(circle, var(--surface) 35%, var(--selected) 36%); border: 3px solid var(--accent); border-radius: 50%; transition: transform 2.2s cubic-bezier(.12,.75,.16,1); }
  .disc span { position: absolute; top: 11px; height: 81px; left: 50%; margin-left: -22px; width: 44px; text-align: center; font-size: 12px; transform-origin: bottom; }
  @media (prefers-reduced-motion: reduce) { .disc { transition: none; } }
</style>
