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
  import Loading from '../../components/Loading.svelte';
  import EnvelopeArt from './EnvelopeArt.svelte';
  import Gift from './Gift.svelte';
  import { toUnits } from './model.ts';
  import WheelDialog from './Wheel.svelte';

  /** `skin`: the envelope's skin as its chat card showed it, worn while the envelope loads. */
  let { names = {}, panel, act, active, owner, client, run, busy, close, changed, viewer, issue = '', skin }: {
    names?: Record<string, string>; panel: Panel; act: Act; active: ThreadRow; owner: string; client: Messenger; viewer: number | null;
    run: (fn: () => Promise<void>) => void; busy: boolean; close: () => void; changed: () => Promise<void>; issue?: string; skin?: string | null;
  } = $props();
  const { t, format, settings } = display();
  const { refreshWallet } = useMessages();
  let config = $state.raw<EnvelopeConfig>();
  let wheel = $state.raw<Wheel>();
  let envelope = $state.raw<Envelope>();
  let recipient = $state('');
  let fresh = $state(false);
  // The send form's amount and head count, shown live on the red side.
  let amount = $state('10');
  let count = $state('5');
  const opened = $derived(envelope?.mine != null);
  const spent = $derived(!!envelope && !opened && (['done', 'expired', 'failed'].includes(envelope.state) || !envelope.left));
  const openable = $derived(!!envelope && envelope.state === 'open' && envelope.left > 0 && !envelope.yours && envelope.mine == null);
  const share = $derived(envelope ? Math.round((envelope.shares - envelope.left) / Math.max(1, envelope.shares) * 100) : 0);
  // What you wear from the Rays shop: the wheel you spin, and the envelope a new one is sent in.
  const yours = $derived(viewer ? lookOf({ id: viewer }) : undefined);
  const when = (at: number) => new Date(at * 1000).toLocaleString(settings.language, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' });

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
    fresh = true;
    void refreshWallet();
    await changed();
  }
</script>

{#if panel.kind === 'wheel'}
  {#if !viewer}<p>{t('Sign in')}</p>
  {:else if wheel}<WheelDialog {names} {wheel} {busy} {close} skin={yours?.wheel} finished={changed} spin={() => act({ kind: 'spin' })}/>
  {:else if !busy}<button class="action" onclick={load}>{t('Try again')}</button>{/if}
{:else}
  <div class="split">
    {#if config}
      <EnvelopeArt amount={toUnits(amount) ? amount.trim() : undefined} caption={active.name} skin={yours?.envelope}/>
    {:else if envelope}
      <EnvelopeArt amount={orn(opened ? envelope.mine! : envelope.orn)} from={envelope.sender} caption={format('From {0}', envelope.sender.name)}
        picture={client.picture} {opened} {fresh} {spent} skin={envelope.skin}/>
    {:else}
      <EnvelopeArt skin={panel.kind === 'gift' ? yours?.envelope : skin}/>
    {/if}
    <section class="side">
      {#if !viewer}
        <header class="head"><h2>{t('Red envelope')}</h2></header>
        <div class="row"><p class="note">{t('Sign in to Orien Network to open red envelopes.')}</p></div>
        <div class="foot single"><button class="action" onclick={close}>{t('Close')}</button></div>
      {:else if config}
        <Gift bind:amount bind:count update={next => config = next} {active} {owner} {viewer} {config} {act} {busy} {run} {close} {changed}/>
        {#if issue}<div class="row"><p class="alert" role="alert">{issue}</p></div>{/if}
      {:else if envelope}
        <header class="head">
          {#if opened}
            <h2>{orn(envelope.mine!)} {t('ORN for you')}</h2>
            <p>{#if recipient && recipient !== owner}{t("Paid to your wallet linked to Orien Network, as this one isn't linked.")}{:else}{format('From {0}', envelope.sender.name)}{/if}</p>
          {:else}
            <h2>{t('Red envelope')}</h2>
            <p>{format('From {0}', envelope.sender.name)}</p>
          {/if}
        </header>
        <div class="row pair"><span>{t('Red envelope')}</span><b>{orn(envelope.orn)} ORN</b></div>
        <div class="row meter">
          <div class="line">
            <span>{format('{0} of {1} opened', envelope.shares - envelope.left, envelope.shares)}</span>
            {#if envelope.expires && envelope.state !== 'expired'}<small>{format('Until {0}', when(envelope.expires))}</small>{/if}
          </div>
          <i class="track"><i style:width={share + '%'}></i></i>
        </div>
        {#if !openable && !opened}
          <div class="row">
            <p class="note">
              {#if envelope.state === 'settling'}{t('This envelope is on its way. It can be opened as soon as the network settles the payment.')}
              {:else if envelope.state === 'expired'}{t('This envelope has expired.')}
              {:else if envelope.state === 'failed'}{t("This envelope didn't arrive")}
              {:else if !envelope.left}{t('All opened')}
              {:else if envelope.yours}{t("Others can open it until it's all gone or a day has passed. Whatever's left then comes back to you.")}{/if}
            </p>
          </div>
        {/if}
        {#each envelope.claims as claim}
          <div class="row claim">
            <Avatar name={claim.name} id={claim.id} file={claim.picture} load={client.picture} size={30}/>
            <div class="who"><span use:named={lookOf(claim)}>{claim.name}</span><Sign look={lookOf(claim)} size={14}/>{#if claim.luckiest}<small class="lucky">👑 {t('Luckiest')}</small>{/if}</div>
            <b>{orn(claim.orn)} ORN</b>
          </div>
        {/each}
        {#if issue}<div class="row"><p class="alert" role="alert">{issue}</p></div>{/if}
        {#if openable}
          <div class="foot">
            <button class="action" disabled={busy} onclick={close}>{t('Close')}</button>
            <button class="action primary" disabled={busy} onclick={() => run(claim)}>{busy ? t('Loading…') : t('Open')}</button>
          </div>
        {:else if envelope.state === 'settling'}
          <div class="foot">
            <button class="action" disabled={busy} onclick={close}>{t('Close')}</button>
            <button class="action primary" disabled={busy} onclick={load}>{t('Refresh')}</button>
          </div>
        {:else}
          <div class="foot single"><button class="action" disabled={busy} onclick={close}>{t('Close')}</button></div>
        {/if}
      {:else}
        <header class="head"><h2>{t('Red envelope')}</h2></header>
        {#if busy}
          <div class="row"><Loading/></div>
        {:else}
          {#if issue}<div class="row"><p class="alert" role="alert">{issue}</p></div>{/if}
          <div class="foot">
            <button class="action" onclick={close}>{t('Close')}</button>
            <button class="action primary" onclick={load}>{t('Try again')}</button>
          </div>
        {/if}
      {/if}
    </section>
  </div>
{/if}

<style>
  /* Red side on the left, the steps on the right; lines run edge to edge
     across the right column and its text keeps the gutter. */
  .split { display: grid; grid-template-columns: 264px minmax(0, 1fr); min-height: 440px; max-height: min(720px, calc(100dvh - 32px)); }
  .side { --gutter: 28px; position: relative; display: flex; flex-direction: column; min-width: 0; min-height: 0; overflow-y: auto; overscroll-behavior: contain;
    overflow-wrap: anywhere; font-variant-numeric: tabular-nums; }
  .side :global(.head) { display: grid; gap: 4px; padding: 26px 60px 20px var(--gutter); }
  .side :global(.head h2) { font-size: 18px; line-height: 1.3; font-weight: 640; letter-spacing: -.02em; color: var(--ink); }
  .side :global(.head p) { color: var(--dim); font-size: 13px; line-height: 1.45; }
  .side :global(.row) { display: grid; gap: 10px; padding: 16px var(--gutter); border-top: 1px solid var(--stroke); }
  .side :global(.row.pair) { display: flex; align-items: baseline; justify-content: space-between; gap: 16px; padding-block: 12px; }
  .side :global(.row.pair > span) { color: var(--dim); flex: none; }
  .side :global(.row.pair > b) { color: var(--ink); font-weight: 520; text-align: right; min-width: 0; }
  .side :global(.row.pair.total) { padding-block: 15px; }
  .side :global(.row.pair.total > span) { color: var(--ink); font-weight: 540; }
  .side :global(.row.pair.total > b) { font-size: 17px; font-weight: 640; letter-spacing: -.01em; }
  .side :global(.label) { font-size: 12px; font-weight: 520; color: var(--dim); }
  .side :global(.note) { font-size: 12.5px; line-height: 1.55; color: var(--dim); white-space: normal; }
  .side :global(.alert) { padding: 0; border: 0; background: none; color: var(--danger, #ff9d9d); font-size: 13px; line-height: 1.5; white-space: normal; }
  .side :global(.foot) { position: sticky; bottom: 0; z-index: 1; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.6fr); gap: 10px;
    margin-top: auto; padding: 16px var(--gutter) 20px; border-top: 1px solid var(--stroke); background: var(--panel); }
  .side :global(.foot.single) { grid-template-columns: minmax(0, 1fr); }
  .side :global(.foot .action) { min-height: 42px; border-radius: 10px; font-size: 14px; font-weight: 560; justify-content: center; }
  .side :global(.foot .action:not(.primary)) { background: none; color: var(--quiet); }
  .side :global(.foot .action:not(.primary):enabled:hover) { color: var(--ink); background: var(--surface); }
  .side :global(.foot .action.primary) { border-color: transparent; }
  .side :global(.foot .action:disabled) { opacity: .45; }

  .meter .line { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; color: var(--ink); }
  .meter small { color: var(--dim); font-size: 12px; text-align: right; }
  .track { display: block; height: 2px; background: var(--stroke); overflow: hidden; }
  .track i { display: block; height: 100%; background: #e8404a; }
  .claim { display: flex !important; align-items: center; gap: 11px; padding-block: 11px !important; }
  .who { display: flex; align-items: center; gap: 4px; min-width: 0; }
  .who span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .lucky { margin-left: 6px; color: #f2c94c; font-size: 11.5px; font-weight: 560; white-space: nowrap; }
  .claim b { margin-left: auto; white-space: nowrap; font-weight: 540; }

  @media (max-width: 640px) {
    .split { grid-template-columns: minmax(0, 1fr); min-height: 0; overflow-y: auto; max-height: calc(100dvh - 24px - env(safe-area-inset-top)); }
    .side { --gutter: 22px; overflow: visible; }
    .side :global(.foot) { padding-bottom: calc(18px + env(safe-area-inset-bottom)); }
  }
</style>
