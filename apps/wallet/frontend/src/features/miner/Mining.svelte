<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import Pickaxe from '@lucide/svelte/icons/pickaxe';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import { display } from '../../preferences.svelte.ts';
  import { dateTime, hashrate, loadPage, shortAddress, type ExplorerRead, type Overview } from '../../services/explorer.ts';
  import { estimate, speed } from '../../services/miner.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import type { MiningSession } from './session.svelte.ts';
  import Processor from './Processor.svelte';
  import Rigs from './Rigs.svelte';
  import SpeedChart from './SpeedChart.svelte';
  import { phone } from '../../platform.ts';
  import CrewStrip from '../crew/CrewStrip.svelte';
  import type { CrewPage } from '../../services/community.ts';

  let { miner, read, snapshot, menu, banner, rewards, exit, editProfile, crew }: {
    editProfile: () => void;
    /** Your crew's week, where Orien Network is signed in. */
    crew?: { load: () => Promise<CrewPage>; open: () => void };
    miner?: MiningSession; read?: ExplorerRead; snapshot: Snapshot;
    menu: Snippet; banner?: Snippet<[boolean?, boolean?]>; rewards: () => void; exit: () => void;
  } = $props();
  const { t, format, settings } = display();
  let rigs = $state<Rigs>();
  // iPhones never mine (Apple doesn't allow it): there the page is Your rigs.
  let machines = $state(phone);
  let overview = $state.raw<Overview>();
  let loading = $state(false);
  let networkFailed = $state(false);
  let serial = 0;
  const view = $derived(miner?.view);
  const s = $derived(view?.status);
  const address = $derived(miner?.active && s?.address || snapshot.overview.address);
  const sameWallet = $derived(address === snapshot.overview.address);
  const wallet = $derived(snapshot.wallets?.find(w => w.address === address)?.name ||
    (sameWallet && snapshot.walletName) || shortAddress(address));
  const walletIcon = $derived(snapshot.wallets?.find(w => w.address === address)?.icon);
  const reward = $derived(sameWallet ? snapshot.entries.find(row => row.kind === 'mining' && row.direction === 'received') : view?.last_reward);
  const net = $derived(overview?.hashrate?.per_second || 0);
  const value = $derived(speed(s));
  const share = $derived(net > 0 && value > 0 ? value / net : 0);
  const left = $derived(overview && miner ? Math.ceil(overview.epoch_started + overview.epoch_seconds - miner.now / 1000) : NaN);
  const rate = $derived(estimate(s?.one_in ? value * 3600 / s.one_in : 0));
  const offline = $derived(!!snapshot.overview.offline);
  const preparing = $derived(s?.running && (s.preparing || !value));
  const stateLabel = $derived(miner?.stale ? t('Not available') : view?.paused ||
    (preparing ? t(s?.preparing ? 'Getting ready (about a minute)' : 'Starting…') : t(s?.running ? 'Running' : 'Stopped')));
  const error = $derived.by(() => {
    switch (miner?.error) {
      case 'settings': return 'Couldn’t save the processor setting. Check available disk space and try again.';
      case 'invalid': return 'Choose a core count within the available range.';
      case 'benchmark': return 'The benchmark couldn’t start. Check the mining status before trying again.';
      case 'changed': case 'missing': return 'The wallet or miner changed. Check the payout wallet and try again.';
      case 'pages': return 'Couldn’t enable large pages. Mining can continue with ordinary memory.';
      case 'busy': return 'The miner is busy. Wait for the current operation to finish.';
      default: return miner?.error ? 'Couldn’t confirm the change. Check the current status before trying again.' : '';
    }
  });

  function duration(seconds: number) {
    const mins = Math.floor(seconds / 60);
    return mins < 1 ? t('Just started') : mins < 60 ? mins + ' min' : Math.floor(mins / 60) + ' h ' + mins % 60 + ' min';
  }

  async function network() {
    if (!read || loading) return;
    loading = true;
    const id = ++serial;
    try {
      const data = await loadPage(read, { kind: 'overview' });
      if (id !== serial) return;
      overview = data;
      networkFailed = false;
    } catch {
      if (id !== serial) return;
      overview = undefined;
      networkFailed = true;
    } finally { if (id === serial) loading = false; }
  }

  export function showRigs() { machines = true; }

  export function refresh() {
    void miner?.refresh();
    if (machines && !settings.hidden) void miner?.loadRigs();
    void network();
  }

  export function keyboard(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    if (rigs?.back()) return;
    if (machines && !phone) machines = false;
    else exit();
  }

  onMount(() => {
    refresh();
    const timer = setInterval(() => { if (!document.hidden) void network(); }, 60_000);
    return () => { ++serial; clearInterval(timer); };
  });
</script>

<div class="mining">
  <header data-tauri-drag-region>
    {@render menu()}
    <h1><Pickaxe size={17}/>{t('Mining')}</h1>
    <div class="drag" data-tauri-drag-region></div>
    {@render banner?.(!!miner?.pending || loading || !!miner?.editing, true)}
  </header>
  <main>
    <svelte:boundary>
    {#snippet failed(_error, reset)}
      <div class="empty" role="alert">
        {t('Not available')}
        <button class="action" onclick={() => { refresh(); reset(); }}>{t('Try again')}</button>
      </div>
    {/snippet}
    {#if settings.hidden}
      <div class="empty">
        {#if miner?.active}
          <button class="action" disabled={!!miner.pending} onclick={() => miner?.act({ kind: 'stop' })}>{t('Stop mining')}</button>
        {/if}
        <button class="action" onclick={() => settings.hidden = false}>{t('Show balance')}</button>
      </div>
    {:else}
      <nav aria-label={t('Mining')}>
        {#if !phone}<button aria-pressed={!machines} onclick={() => machines = false}>{t('This computer')}</button>{/if}
        <button aria-pressed={machines} onclick={() => machines = true}>{t('Your rigs')}</button>
        <button class="rewards" onclick={rewards}>{t('Mining rewards')}<ChevronRight size={14}/></button>
      </nav>
      {#if view?.report_error}
        <p class="warning" role="status">This computer couldn’t update Your rigs. Mining continues locally.</p>
      {/if}
      {#if !miner}
        <div class="empty" role="status">{t('Not available')}</div>
      {:else if machines}
        <Rigs bind:this={rigs} {miner} {editProfile} address={snapshot.overview.address} {net}/>
      {:else if !view || !s}
        <div class="empty" role="status">
          {#if miner.stale}
            {t('Not available')}<button class="action" onclick={() => miner?.refresh()}>{t('Try again')}</button>
          {:else}{t('Loading…')}{/if}
        </div>
      {:else}
        <div class="headline">
          <div>
            <h2 role="status"><i class:on={miner.active && !miner.stale}></i>{stateLabel}</h2>
            <p>{t('To')} <strong title={address}>{#if walletIcon}{walletIcon} {/if}{wallet}</strong> · <code>{shortAddress(address)}</code></p>
            {#if !sameWallet}<p>Switching wallets keeps the original payout address. Stop and start again to mine for this wallet.</p>{/if}
          </div>
          <button class="action toggle" class:start={!miner.active}
            disabled={!!miner.pending || (!miner.active && (miner.stale || offline || !!s.bench))}
            onclick={() => miner?.act(miner.active ? { kind: 'stop' } : { kind: 'start', threads: view.threads })}>
            {#if miner.pending === 'stop'}Stopping…
            {:else if miner.pending === 'start' || miner.pending === 'restart'}{t('Getting ready…')}
            {:else if miner.active}<Square size={13}/>{t('Stop mining')}
            {:else}<Play size={14}/>{t('Start mining')}{/if}
          </button>
        </div>

        {#if miner.stale}
          <div class="warning" role="alert">Couldn’t refresh the miner. Readings may be out of date.
            <button class="action" onclick={() => miner?.refresh()}>{t('Try again')}</button>
          </div>
        {/if}
        {#if error}<p class="warning" role="alert">{error}</p>{/if}
        {#if view.power_warning}<p class="warning" role="status">{view.power_warning}</p>{/if}
        {#if view.settings_error}<p class="warning" role="alert">Processor settings couldn’t be read or saved. Changes may not persist.</p>{/if}
        {#if offline || (!miner.active && s.problem === 'offline')}
          <p class="warning" role="status">No validators answered. Check the network connection and refresh the wallet.</p>
        {:else if s.problem && !miner.active}
          <p class="warning" role="alert">Mining stopped unexpectedly. Try again with fewer cores.</p>
        {/if}

        <dl class="facts">
          <div><dt>{t('Your speed')}</dt><dd>{value ? hashrate(value) : '—'}</dd></div>
          <div><dt>{t('Network hashrate')}</dt><dd>{net ? hashrate(net) : '—'}</dd></div>
          <div><dt>{t('Your share')}</dt><dd>{share ? share.toLocaleString(settings.language, { style: 'percent', maximumSignificantDigits: 3 }) : '—'}</dd></div>
          <div><dt>{t('Next checkpoint')}</dt><dd>{!Number.isFinite(left) ? '—' : left <= 0 ? t('any moment') : left >= 60 ? Math.floor(left / 60) + ' min' : left + ' s'}</dd></div>
        </dl>
        {#if crew}<CrewStrip load={crew.load} open={crew.open}/>{/if}
        {#if networkFailed}
          <div class="warning">{t('Network hashrate')} · {t('Not available')}
            <button class="action" disabled={loading} onclick={network}>{t('Try again')}</button>
          </div>
        {/if}
        <div class="columns">
          <section>
            <SpeedChart points={miner.points} now={miner.now} active={miner.active}/>
            <dl class="readings">
              <div><dt>{t('Shares this hour')}</dt><dd>{s.running && s.epoch !== null ? format('{0} found · {1} counted', s.found, s.taken) : '—'}</dd></div>
              <div><dt>{t(rate && rate.unit !== 'shares' ? 'Each share' : 'Shares an hour')} · {t('estimated')}</dt>
                <dd>{rate ? rate.value.toLocaleString(settings.language) + (rate.unit === 'shares' ? '' : ' ' + rate.unit) : '—'}</dd></div>
              <div><dt>{t('Last reward')}</dt>
                <dd title={reward ? dateTime(reward.time, settings.language) : undefined}>{reward ? '+' + reward.amount + ' ORN' : sameWallet ? t('none yet') : '—'}</dd></div>
              <div><dt>{t('Mining for')}</dt><dd>{s.running ? duration(view.seconds) : '—'}</dd></div>
              <div><dt>{t('Cores in use')}</dt><dd>{s.running ? s.threads : 0} / {s.cores}</dd></div>
              <div><dt>{t('Memory')}</dt><dd>{!s.running || preparing ? '—' : t(s.light ? 'Light mode' : s.large_pages ? 'Large pages' : 'Normal')}</dd></div>
            </dl>
          </section>
          <Processor {view} {miner} {offline} {sameWallet}/>
        </div>
        <footer>
          {#if s.running && s.light}<p>{t('Light mode: not enough free memory for full speed, so it mines more slowly.')}</p>
          {:else if s.running && s.large_pages}<p>{t('Mining in large pages of memory, for extra speed.')}</p>{/if}
          <p>{#if s.running && s.one_in}{format('About one try in {0} makes a share.', s.one_in)}{' '}{/if}{t('Rewards depend on how much everyone else mines.')}</p>
          <p>{t('Earn a share of each hour\'s new ORN while this app is open.')} {t('Needs about 2 GB of memory.')}</p>
          <p>{format('Mining continues while locked. Signed-in computers report their speed and payout address to {0}.', t('Your rigs'))}</p>
        </footer>
      {/if}
    {/if}
    </svelte:boundary>
  </main>
</div>

<style>
  .mining { height: 100%; display: grid; grid-template-rows: 50px minmax(0, 1fr); font-size: 13px; font-variant-numeric: tabular-nums; }
  header, h1, .headline, h2, .warning, nav, .rewards { display: flex; align-items: center; gap: 9px; }
  header { border-bottom: 1px solid var(--stroke); padding: 0 20px 0 var(--traffic, 26px); color: var(--dim); }
  .drag { flex: 1; align-self: stretch; }
  h1 { color: var(--ink); font-weight: 540; font-size: 13px; }
  /* Text keeps the gutter; dividing lines reach both edges. */
  main { overflow: auto; margin-left: var(--inset, 0px); --gutter: clamp(22px, 3vw, 54px); padding: 0 var(--gutter) 32px; }
  nav { gap: 25px; border-bottom: 1px solid var(--stroke); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); flex-wrap: wrap; color: var(--dim); }
  nav button { min-height: 45px; font-weight: 490; position: relative; }
  nav button:hover, nav button[aria-pressed=true] { color: var(--ink); }
  nav button[aria-pressed=true]::after { content: ''; position: absolute; inset: auto 0 -1px; background: var(--accent); height: 2px; }
  .rewards { margin-left: auto; gap: 4px; font-size: 12px; }
  .headline { justify-content: space-between; padding: 24px 0 4px; }
  h2 { font-weight: 530; font-size: 19px; letter-spacing: -.025em; margin-bottom: 5px; }
  i { width: 8px; height: 8px; background: var(--dim); border-radius: 50%; flex-shrink: 0; }
  i.on { background: var(--good); }
  p, dt { color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  strong { color: var(--quiet); font-weight: 500; }
  code { font: 11.5px ui-monospace, Menlo, monospace; }
  .toggle { min-height: 34px; padding-inline: 16px; flex-shrink: 0; }
  .toggle.start { color: var(--background); background: var(--ink); }
  .toggle.start:hover:enabled { color: var(--background); background: var(--quiet); }
  .warning { margin-top: 12px; padding: 10px 12px; justify-content: space-between; background: var(--surface); color: var(--quiet); border-radius: 6px; }
  .facts { display: grid; grid-template-columns: repeat(4,minmax(0,1fr)); padding-block: 22px; border-bottom: 1px solid var(--stroke); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  .facts div + div { padding-left: clamp(16px, 2.4vw, 42px); border-left: 1px solid var(--stroke); }
  .facts dd { font-size: clamp(21px, 2vw, 28px); font-weight: 505; letter-spacing: -.035em; margin-top: 4px; }
  .columns { display: grid; grid-template-columns: minmax(0, 1.8fr) minmax(245px, 1fr); gap: clamp(24px, 3vw, 50px); }
  .columns > :global(*) { padding-block: 24px; }
  section { min-width: 0; border-right: 1px solid var(--stroke); padding-right: clamp(24px, 3vw, 50px); }
  .readings { display: grid; grid-template-columns: 1fr 1fr; gap: 15px 20px; margin-top: 20px; }
  .readings dd { font-size: 14px; margin-top: 3px; font-weight: 480; }
  footer { padding-top: 15px; border-top: 1px solid var(--stroke); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  footer p { font-size: 12px; }
  @media (max-width: 820px) {
    .columns { grid-template-columns: 1fr; }
    section { padding-right: 0; border-right: none; }
    .facts { grid-template-columns: repeat(2, 1fr); row-gap: 16px; }
    .facts div:nth-child(3) { border: none; padding-left: 0; }
  }
  @media (max-width: 540px) {
    header { padding: 0 8px; }
    main { --gutter: 16px; }
    nav { gap: 0 14px; }
    .headline { flex-wrap: wrap; }
    .toggle { width: 100%; }
  }
</style>
