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
  // The send form's amount and head count, shown live in the red top.
  let amount = $state('10');
  let count = $state('5');
  const opened = $derived(envelope?.mine != null);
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
  <div class="stack">
    {#if config}
      <EnvelopeArt amount={toUnits(amount) ? amount.trim() : '0'} caption={active.name} skin={yours?.envelope}/>
    {:else if envelope}
      <EnvelopeArt amount={orn(opened ? envelope.mine! : envelope.orn)} unit={opened ? '' : 'ORN'} label={opened ? t('ORN for you') : undefined}
        from={envelope.sender} caption={format('From {0}', envelope.sender.name)} picture={client.picture} {fresh} skin={envelope.skin}/>
    {:else}
      <EnvelopeArt skin={panel.kind === 'gift' ? yours?.envelope : skin}/>
    {/if}
    <section class="side">
      {#if !viewer}
        <div class="row"><p class="note">{t('Sign in to Orien Network to open red envelopes.')}</p></div>
      {:else if config}
        <Gift bind:amount bind:count update={next => config = next} {active} {owner} {viewer} {config} {act} {busy} {run} {close} {changed}/>
        {#if issue}<div class="row"><p class="alert" role="alert">{issue}</p></div>{/if}
      {:else if envelope}
        {#if opened && recipient && recipient !== owner}
          <div class="row"><p class="note">{t("Paid to your wallet linked to Orien Network, as this one isn't linked.")}</p></div>
        {/if}
        <div class="row meter">
          <div class="line">
            <span>{format('{0} of {1} opened', envelope.shares - envelope.left, envelope.shares)}</span>
            {#if !opened && !openable}<span class="state">
              {#if envelope.state === 'settling'}{t('Awaiting confirmation')}
              {:else if envelope.state === 'expired'}{t('This envelope has expired.')}
              {:else if envelope.state === 'failed'}{t("This envelope didn't arrive")}
              {:else if !envelope.left}{t('All opened')}
              {:else if envelope.expires}{format('Until {0}', when(envelope.expires))}{/if}
            </span>{:else if envelope.expires && envelope.left}<small>{format('Until {0}', when(envelope.expires))}</small>{/if}
          </div>
          <i class="track"><i style:width={share + '%'}></i></i>
        </div>
        {#if envelope.state === 'settling'}
          <div class="row"><p class="note">{t('This envelope is on its way. It can be opened as soon as the network settles the payment.')}</p></div>
        {:else if envelope.yours && envelope.state === 'open' && envelope.left}
          <div class="row"><p class="note">{t("Others can open it until it's all gone or a day has passed. Whatever's left then comes back to you.")}</p></div>
        {/if}
        {#if envelope.claims.length}
          <div class="claims">
            {#each envelope.claims as claim}
              <div class="claim" class:me={claim.id === viewer}>
                <Avatar name={claim.name} id={claim.id} file={claim.picture} load={client.picture} size={28}/>
                <div class="who"><span use:named={lookOf(claim)}>{claim.name}</span><Sign look={lookOf(claim)} size={14}/>{#if claim.luckiest}<small class="lucky">{t('Luckiest')}</small>{/if}</div>
                <b>{orn(claim.orn)} ORN</b>
              </div>
            {/each}
          </div>
        {/if}
        {#if issue}<div class="row"><p class="alert" role="alert">{issue}</p></div>{/if}
        {#if openable}
          <div class="foot single"><button class="action gold" disabled={busy} onclick={() => run(claim)}>{busy ? t('Loading…') : t('Open')}</button></div>
        {:else if envelope.state === 'settling'}
          <div class="foot single"><button class="action" disabled={busy} onclick={load}>{t('Refresh')}</button></div>
        {/if}
      {:else if busy}
        <div class="row"><Loading/></div>
      {:else}
        {#if issue}<div class="row"><p class="alert" role="alert">{issue}</p></div>{/if}
        <div class="foot single"><button class="action" onclick={load}>{t('Try again')}</button></div>
      {/if}
    </section>
  </div>
{/if}

<style>
  /* Red and gold on top, then rows split by edge-to-edge hairlines; text keeps the gutter. */
  /* Fills the dialog's own height limit and scrolls as one, so nothing is ever cut off. */
  .stack { display: flex; flex-direction: column; flex: 1 1 auto; min-height: 0; overflow-y: auto; overscroll-behavior: contain; }
  .side { --gutter: 24px; display: flex; flex-direction: column; flex: 1 0 auto; min-width: 0; overflow-wrap: anywhere; font-variant-numeric: tabular-nums; }
  .side > :global(:first-child) { border-top: 0; }
  .side :global(.head) { display: grid; gap: 3px; padding: 18px var(--gutter) 14px; }
  .side :global(.head h2) { font-size: 16px; line-height: 1.3; font-weight: 640; letter-spacing: -.015em; color: var(--ink); }
  .side :global(.head p) { color: var(--dim); font-size: 12.5px; line-height: 1.45; }
  .side :global(.row) { display: grid; gap: 10px; padding: 14px var(--gutter); border-top: 1px solid var(--stroke); }
  .side :global(.row.pair) { display: flex; align-items: baseline; justify-content: space-between; gap: 16px; padding-block: 11px; }
  .side :global(.row.pair > span) { color: var(--dim); flex: none; }
  .side :global(.row.pair > b) { color: var(--ink); font-weight: 520; text-align: right; min-width: 0; }
  .side :global(.row.pair.total) { padding-block: 13px; }
  .side :global(.row.pair.total > span) { color: var(--ink); font-weight: 540; }
  .side :global(.row.pair.total > b) { font-size: 17px; font-weight: 660; letter-spacing: -.01em; }
  .side :global(.label) { font-size: 12px; font-weight: 520; color: var(--dim); }
  .side :global(.note) { font-size: 12.5px; line-height: 1.55; color: var(--dim); white-space: normal; }
  .side :global(.alert) { padding: 0; border: 0; background: none; color: var(--danger, #ff9d9d); font-size: 13px; line-height: 1.5; white-space: normal; }
  .side :global(.foot) { position: sticky; bottom: 0; z-index: 1; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.6fr); gap: 10px;
    margin-top: auto; padding: 14px var(--gutter) 18px; border-top: 1px solid var(--stroke); background: var(--panel); }
  .side :global(.foot.single) { grid-template-columns: minmax(0, 1fr); }
  .side :global(.foot .action) { min-height: 44px; border-radius: 10px; font-size: 14px; font-weight: 560; justify-content: center; }
  .side :global(.foot .action:not(.primary, .gold)) { background: none; color: var(--quiet); }
  .side :global(.foot .action:not(.primary, .gold):enabled:hover) { color: var(--ink); background: var(--surface); }
  .side :global(.foot .action.primary) { border-color: transparent; }
  .side :global(.foot .action:disabled) { opacity: .45; }
  /* Open: a gold button, the one moment worth the colour. */
  .side :global(.foot .action.gold) { min-height: 46px; border: 0; color: #4a1606; font-weight: 680; font-size: 15px;
    background: linear-gradient(180deg, #ffe796, #f5bb45 55%, #e29c2b); box-shadow: inset 0 1px #fff6cf, inset 0 -1px #b8711c, 0 6px 18px -6px #f0a83a99; }
  .side :global(.foot .action.gold:enabled:hover) { filter: brightness(1.07) saturate(1.05); }

  .meter .line { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; color: var(--ink); font-weight: 520; }
  .meter small, .meter .state { color: var(--dim); font-size: 12px; font-weight: 480; text-align: right; }
  .track { display: block; height: 3px; border-radius: 2px; background: var(--stroke); overflow: hidden; }
  .track i { display: block; height: 100%; background: linear-gradient(90deg, #f0ac3a, #ffd978); }
  .claims { border-top: 1px solid var(--stroke); padding-bottom: 6px; }
  .claim { display: flex; align-items: center; gap: 10px; padding: 8px var(--gutter); }
  .claim + .claim { border-top: 1px solid var(--stroke); }
  .claim.me { background: color-mix(in srgb, #f5bb45 9%, transparent); }
  .who { display: flex; align-items: center; gap: 4px; min-width: 0; }
  .who span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .lucky { flex: none; margin-left: 6px; padding: 1px 7px; border: 1px solid #f2c94c80; border-radius: 99px; color: #f2c94c; font-size: 11px; font-weight: 600; white-space: nowrap; }
  .claim b { margin-left: auto; white-space: nowrap; font-weight: 560; }

  @media (max-width: 560px) {
    .side { --gutter: 20px; }
    .side :global(.foot) { padding-bottom: calc(16px + env(safe-area-inset-bottom)); }
  }
</style>
