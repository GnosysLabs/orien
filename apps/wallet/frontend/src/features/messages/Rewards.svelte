<script lang="ts">
  import { onMount } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { orn } from '../../services/explorer.ts';
  import type { Act, Envelope, EnvelopeConfig, Messenger, ThreadRow, Wheel } from '../../services/messages.ts';
  import { useMessages } from './mailbox.svelte.ts';
  import type { Panel } from './model.ts';
  import Avatar from './Avatar.svelte';
  import { named } from '../looks/looks.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import Sign from '../looks/Sign.svelte';
  import EnvelopeCard from './Envelope.svelte';
  import Gift from './Gift.svelte';
  import WheelDialog from './Wheel.svelte';

  let { names = {}, panel, act, active, owner, client, run, busy, close, changed, viewer }: {
    names?: Record<string, string>; panel: Panel; act: Act; active: ThreadRow; owner: string; client: Messenger; viewer: number | null;
    run: (fn: () => Promise<void>) => void; busy: boolean; close: () => void; changed: () => Promise<void>;
  } = $props();
  const { t, format, settings } = display();
  const { refreshWallet } = useMessages();
  let config = $state.raw<EnvelopeConfig>();
  let wheel = $state.raw<Wheel>();
  let envelope = $state.raw<Envelope>();
  let recipient = $state('');

  function load() {
    const target = panel;
    if (!viewer) return;
    run(async () => {
      if (target.kind === 'gift') config = await act({ kind: 'config' });
      if (target.kind === 'wheel') wheel = await act({ kind: 'wheel' });
      if (target.kind === 'envelope') envelope = await act({ kind: 'envelope', id: target.id });
    });
  }
  onMount(load);
  async function claim() {
    if (!envelope) return;
    const result = await act({ kind: 'claim', id: envelope.id, wallet: owner });
    envelope = result.envelope;
    recipient = result.wallet;
    void refreshWallet();
    await changed();
  }
</script>

{#if !viewer}
  <p>{panel.kind === 'wheel' ? t('Sign in') : t('Sign in to Orien Network to open red envelopes.')}</p>
{:else if panel.kind === 'wheel' && wheel}
  <WheelDialog {names} {wheel} {busy} {close} finished={changed} spin={() => act({ kind: 'spin' })}/>
{:else if config || envelope}
  <div class="card">
    <div class="intro">
      <EnvelopeCard gift={envelope} recipient={active.name} picture={client.picture} detail/>
      {#if config}
        {#if config.hours === 24}<p>{t("Others can open it until it's all gone or a day has passed. Whatever's left then comes back to you.")}</p>
        {:else}<p>{config.hours} h</p>{/if}
        {#if config.allowance_per_mille === 1}
          <small>{t("A little extra, 0.1%, covers the network's fees for paying it out; what isn't used comes back too.")}</small>
        {:else if config.allowance_per_mille > 0}
          <small>+{config.allowance_per_mille / 10}% {t('Fee')}</small>
        {/if}
      {:else if envelope}
        <p>{format('{0} of {1} opened', envelope.shares - envelope.left, envelope.shares)}</p>
        {#if envelope.expires}
          <small>{new Date(envelope.expires * 1000).toLocaleString(settings.language, {month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit'})}</small>
        {/if}
      {/if}
    </div>
    <div class="body">
      {#if config}
        <Gift update={fresh => config = fresh} {active} {owner} {viewer} {config} {act} {busy} {run} {close} {changed}/>
      {:else if envelope}
        {#if envelope.mine != null}
          <strong class="amount">{orn(envelope.mine)} {t('ORN for you')}</strong>
          {#if recipient && recipient !== owner}<small>{t("Paid to your wallet linked to Orien Network, as this one isn't linked.")}</small>{/if}
        {:else if envelope.state === 'open' && envelope.left > 0 && !envelope.yours}
          <button class="action primary" disabled={busy} onclick={() => run(claim)}>{t('Open')}</button>
        {:else if envelope.state === 'settling'}
          <p>{t('This envelope is on its way. It can be opened as soon as the network settles the payment.')}</p>
          <button class="action" disabled={busy} onclick={load}>{t('Refresh')}</button>
        {:else if envelope.state === 'expired'}<p>{t('This envelope has expired.')}</p>
        {:else if envelope.state === 'failed'}<p>{t("This envelope didn't arrive")}</p>
        {:else if !envelope.left}<p>{t('All opened')}</p>
        {:else if envelope.yours}<p>{t("Others can open it until it's all gone or a day has passed. Whatever's left then comes back to you.")}</p>{/if}
        {#each envelope.claims as claim}
          <div class="claim">
            <Avatar name={claim.name} id={claim.id} file={claim.picture} load={client.picture} size={30}/>
            <div><span use:named={lookOf(claim)}>{claim.name}</span><Sign look={lookOf(claim)} size={14}/>{#if claim.luckiest}<small class="lucky">👑 {t('Luckiest')}</small>{/if}</div>
            <b>{orn(claim.orn)} ORN</b>
          </div>
        {/each}
        <button class="action" disabled={busy} onclick={close}>{t('Close')}</button>
      {/if}
    </div>
  </div>
{:else if !busy}
  <button class="action" onclick={load}>{t('Try again')}</button>
{/if}

<style>
  .card { display: grid; grid-template-columns: 230px minmax(0, 1fr); align-items: center; gap: 32px; }
  .intro, .body { display: grid; min-width: 0; gap: 13px; overflow-wrap: anywhere; }
  .intro { gap: 9px; justify-items: start; }
  p, small { color: var(--dim); line-height: 1.5; }
  .amount { font-size: 21px; font-weight: 560; }
  .claim { display: flex; gap: 9px; align-items: center; }
  .lucky { margin-left: 6px; }
  .claim b { margin-left: auto; white-space: nowrap; font-weight: 540; }
  @media (max-width: 719px) {
    .card { grid-template-columns: minmax(0, 1fr); gap: 22px; }
    .intro { justify-items: center; text-align: center; }
  }
</style>
