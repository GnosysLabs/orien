<script lang="ts">
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Clock from '@lucide/svelte/icons/clock-3';
  import { display } from '../../preferences.svelte.ts';
  import { dateTime, hashrate, loadPage, orn, type ExplorerRead, type Overview,
    type Checkpoint, type Target, type Top, stakeOf } from '../../services/explorer.ts';
  import type { ExplorerNames } from './names.ts';
  import WalletLabel from './WalletLabel.svelte';

  const tabs = ['Checkpoints', 'Top wallets', 'Validators'] as const;
  type Tab = (typeof tabs)[number];
  let { overview, top, tab, changeTab, open, read, busy, wallets }: {
    wallets: ExplorerNames;
    overview: Overview; top?: Top; tab: Tab; changeTab: (next: Tab) => void;
    open: (target: Target) => void; read: ExplorerRead; busy: boolean;
  } = $props();
  const { t, settings } = display();
  // One whose vote is suspended is listed apart, out of sight until asked for.
  const voting = $derived(overview.validators.filter(v => !v.suspended));
  const suspended = $derived(overview.validators.filter(v => v.suspended));
  let showSuspended = $state(false);
  const supply = $derived(overview.supply);
  const recent = $derived(overview.checkpoints);
  const chart = $derived(recent.slice().reverse());
  const peak = $derived(Math.max(1, ...recent.map(c => c.payments)));
  const total = $derived(recent.reduce((sum, c) => sum + c.payments, 0));
  const next = $derived(overview.epoch_started + overview.epoch_seconds);
  let hovered = $state<number>();
  const selected = $derived(chart.find(c => c.epoch === hovered));

  $effect(() => {
    if (tab === 'Top wallets' && top) wallets.lookup(top.holders.map(h => h.address));
    if (tab === 'Validators') wallets.lookup(overview.validators.filter(v => !v.known_as).map(v => v.account));
  });

  let older = $state.raw<Checkpoint[]>([]);
  let more = $state(true);
  let loading = $state(false);
  let retry = $state(false);
  const checkpoints = $derived([...recent, ...older.filter(c => c.epoch < (recent[recent.length - 1]?.epoch ?? 0))]);
  const before = $derived(checkpoints[checkpoints.length - 1]?.epoch);
  // Preserve earlier pages and bridge the gap when a new checkpoint arrives.
  let previous: Checkpoint[] = [];
  $effect(() => {
    const page = recent;
    if (previous.length && page !== previous) {
      const prior = previous;
      const first = page[page.length - 1]?.epoch ?? 0;
      const bridge = prior.filter(c => c.epoch < first);
      if (bridge.length === prior.length) {
        // After a long sleep there may be a gap. Page again from the new tail.
        older = [];
        more = true;
      } else if (bridge.length) {
        older = [...bridge, ...older.filter(c => c.epoch < bridge[bridge.length - 1]!.epoch)];
      }
    }
    previous = page;
  });

  async function loadMore() {
    if (!before || loading) return;
    loading = true;
    try {
      const page = await loadPage(read, { kind: 'checkpoints', before });
      older = [...older, ...page.checkpoints];
      more = page.more && !!page.checkpoints.length;
      retry = false;
    } catch { retry = true; }
    finally { loading = false; }
  }
</script>

{#snippet validator(v: Overview['validators'][number])}
  {@const staked = stakeOf(v)}
  <button class="line validators" class:out={v.suspended} disabled={!v.account} onclick={() => v.account && open({ kind: 'address', address: v.account })}>
    {#if v.account && !v.known_as}
      <WalletLabel address={v.account} name={wallets.get(v.account)} compact/>
    {:else}
      <strong title={v.account ?? undefined}>{v.known_as || t('Launch validator') + ' ' + (v.seat + 1)}</strong>
    {/if}
    <span>{v.up ? '#' + v.epoch : '—'}</span><span>{v.agreed} / {v.of}</span>
    <span>{v.account && staked != null ? orn(staked) : '—'}</span>
    <b class:good={v.up && !v.suspended && v.epoch >= overview.epoch}>{t(!v.up ? 'Not answering' : v.suspended ? 'Vote suspended' : v.epoch < overview.epoch ? 'Catching up' : 'Running')}</b>
    {#if v.account}<ChevronRight size={14}/>{/if}
  </button>
{/snippet}

<dl class="facts">
  <div><dt>{t('ORN released')}</dt><dd title={supply ? orn(supply.released) + ' ORN' : ''}>{supply ? orn(supply.released, 0) : '—'}</dd></div>
  <div><dt>{t('Network hashrate')}</dt><dd>{#if overview.hashrate}
    {@const [value, unit] = hashrate(overview.hashrate.per_second).split(' ')}
    {value} <small>{unit}</small>{:else}—{/if}</dd></div>
  <div><dt>{t('Miners last hour')}</dt><dd>{overview.miners?.last_hour.toLocaleString(settings.language) ?? '—'}</dd></div>
  <div><dt>{t('Wallets holding ORN')}</dt><dd>{supply?.holding.toLocaleString(settings.language) ?? '—'}</dd></div>
</dl>

<div class="sections">
  {#each tabs as section}
    <button class="ui-chip" aria-pressed={tab === section} onclick={() => changeTab(section)}>{t(section)}</button>
  {/each}
  <span class="context"><Clock size={13}/>{t('Next checkpoint')}
    <b title={dateTime(next, settings.language)}>{new Date(next * 1000).toLocaleTimeString(settings.language, { hour: 'numeric', minute: '2-digit' })}</b>
  </span>
</div>

{#if tab === 'Checkpoints'}
  {#if chart.length}
    <section aria-label={t('Transactions')} class="history">
      <div class="legend">
        <strong>{t('Transactions')}</strong><b>{(selected?.payments ?? total).toLocaleString(settings.language)}</b>
        <span>{selected ? '#' + selected.epoch + ' · ' + dateTime(selected.time, settings.language) : chart.length + ' ' + t('Checkpoints').toLocaleLowerCase(settings.language)}</span>
      </div>
      <div class="bars">
        {#each chart as item (item.epoch)}
          <button aria-label={'#' + item.epoch + ' · ' + item.payments + ' ' + t('Transactions')}
            class:highlight={item.epoch === hovered}
            onmouseenter={() => hovered = item.epoch} onmouseleave={() => hovered = undefined}
            onfocus={() => hovered = item.epoch} onblur={() => hovered = undefined}
            onclick={() => open({ kind: 'checkpoint', epoch: item.epoch })}>
            <i style:height={item.payments / peak * 100 + '%'}></i>
          </button>
        {/each}
      </div>
      <div class="axis" style:grid-template-columns={`repeat(${chart.length}, minmax(0, 1fr))`}>
        {#each chart as item, index (item.epoch)}
          {#if index === 0 || index === chart.length - 1 || (index % 6 === 0 && index < chart.length - 3)}
            <span style:grid-column={index + 1}>{new Date(item.time * 1000).toLocaleTimeString(settings.language, { hour: 'numeric', minute: '2-digit' })}</span>
          {/if}
        {/each}
      </div>
    </section>
  {/if}
  <div data-sticky-header="rail" class="line head checkpoints"><span>{t('Checkpoint')}</span><span>{t('Date')}</span><span>{t('Transactions')}</span><span>{t('Agreed by')}</span><span>{t('ORN released')}</span></div>
  {#each checkpoints as c (c.epoch)}
    <button class="line checkpoints" onclick={() => open({ kind: 'checkpoint', epoch: c.epoch })}>
      <strong>#{c.epoch}</strong><span>{dateTime(c.time, settings.language)}</span>
      <span>{c.payments.toLocaleString(settings.language)}</span>
      <span>{c.agreed.length} / {c.of}</span><b title={orn(c.released) + ' ORN'}>{orn(c.released, 2)}</b><ChevronRight size={14}/>
    </button>
  {:else}<p class="empty">{t('No checkpoints yet.')}</p>{/each}
  {#if more && before}
    <button class="more action" disabled={loading} onclick={loadMore}>{t(loading ? 'Loading…' : retry ? 'Try again' : 'Show more')}</button>
  {/if}
{:else if tab === 'Top wallets'}
  {#if top}
    <div data-sticky-header="rail" class="line head holders"><span>#</span><span>{t('Wallet')}</span><span>{t('ORN staked')}</span><span>{t('transactions sent')}</span><span>{t('ORN held')}</span></div>
    {#each top.holders as holder, i (holder.address)}
      <button class="line holders" onclick={() => open({ kind: 'address', address: holder.address })}>
        <span>{i + 1}</span><WalletLabel address={holder.address} name={wallets.get(holder.address)}/>
        <span>{orn(holder.staked)}</span><span>{holder.sent.toLocaleString(settings.language)}</span>
        <b title={orn(holder.holds) + ' ORN'}>{orn(holder.holds, 2)}</b><ChevronRight size={14}/>
      </button>
    {:else}<p class="empty">{t('No wallets yet.')}</p>{/each}
  {:else if busy}<div class="empty">{t('Loading…')}</div>{/if}
{:else}
  <div data-sticky-header="rail" class="line head validators"><span>{t('Validator')}</span><span>{t('Checkpoint')}</span><span>{t('Agreed')}</span><span>{t('ORN staked')}</span><span>{t('Network')}</span></div>
  {#each voting as v (v.seat)}{@render validator(v)}{:else}<p class="empty">{t('No results')}</p>{/each}
  {#if suspended.length}
    <button class="line suspended" aria-expanded={showSuspended} onclick={() => showSuspended = !showSuspended}>
      <span>{t('Vote suspended')}</span><span>{suspended.length}</span><ChevronDown size={14}/>
    </button>
    {#if showSuspended}{#each suspended as v (v.seat)}{@render validator(v)}{/each}{/if}
  {/if}
{/if}

<style>
  .history { padding: 20px 0; }
  .legend, .axis { display: flex; align-items: baseline; color: var(--dim); font-size: 12px; gap: 9px; }
  .legend strong { color: var(--ink); font-size: 13px; }
  .legend b { color: var(--quiet); }
  .legend span { margin-left: auto; }
  .bars { display: flex; height: clamp(64px, 10vh, 128px); margin: 10px -3px 6px; }
  .bars button { display: flex; align-items: end; justify-content: center; flex: 1; padding: 0 3px; }
  i { width: 100%; border-radius: 3px 3px 1px 1px; background: var(--accent); opacity: .55; min-height: 1px; }
  .highlight i { opacity: 1; }
  .axis { display: grid; gap: 0; font-size: 11px; }
  .axis span { white-space: nowrap; justify-self: center; }
  .axis span:first-child { justify-self: start; }
  .axis span:last-child { justify-self: end; }
  .checkpoints { grid-template-columns: 18fr 27fr 15fr 18fr 22fr 16px; }
  .holders { grid-template-columns: 5fr minmax(0, 33fr) 21fr 15fr 26fr 16px; }
  .validators { grid-template-columns: 31fr 16fr 13fr 21fr 19fr 16px; }
  .suspended { grid-template-columns: auto minmax(0, 1fr) 16px; }
  .suspended :global(svg) { transition: transform .15s; }
  .suspended[aria-expanded=true] :global(svg) { transform: rotate(180deg); }
  /* iPhone: no sideways scrolling; each table keeps the columns that matter most. */
  :global(.phone) .checkpoints { grid-template-columns: 22fr 48fr 30fr 14px; }
  :global(.phone) .checkpoints > :global(:is(:nth-child(3), :nth-child(4))) { display: none; }
  /* 11 pt, exact: the hour labels must not run into each other. */
  :global(.phone) .axis { font-size: .6875rem; }
  :global(.phone) .holders { grid-template-columns: 1.5rem minmax(0, 1fr) auto 14px; }
  :global(.phone) .holders > :global(:first-child) { white-space: nowrap; }
  :global(.phone) .holders > :global(:is(:nth-child(3), :nth-child(4))) { display: none; }
  :global(.phone) .validators { grid-template-columns: minmax(0, 1fr) 4.75rem 6.25rem 14px; }
  :global(.phone) .validators > :global(:is(span, b)) { white-space: nowrap; }
  :global(.phone) .validators.out > b { white-space: normal; line-height: 1.2; }
  :global(.phone) .validators > :global(:is(:nth-child(2), :nth-child(3))) { display: none; }
</style>
