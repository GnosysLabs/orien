<script lang="ts">
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import Bell from '@lucide/svelte/icons/bell';
  import PanelLeft from '@lucide/svelte/icons/panel-left';
  import PanelRightOpen from '@lucide/svelte/icons/panel-right-open';
  import PanelRightClose from '@lucide/svelte/icons/panel-right-close';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import type { Asset, Snapshot, Unit, WalletControls } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import CurrencyTabs from './CurrencyTabs.svelte';
  import Activity from '../activity/Activity.svelte';
  import { activitySearch, indexActivity, matches, startOfPeriod, type Filter, type Period, type Row } from '../activity/activity.ts';
  import Community from '../community/Community.svelte';
  import { tipWallet } from '../community/tips.ts';
  import { FeedMemory } from '../community/feed.svelte.ts';
  import { Mailbox, provideMessages, type MessageTarget } from '../messages/mailbox.svelte.ts';
  import Messages from '../messages/Messages.svelte';
  import Explorer from '../explorer/Explorer.svelte';
  import Mining from '../miner/Mining.svelte';
  import Staking from '../staking/Staking.svelte';
  import { MiningSession } from '../miner/session.svelte.ts';
  import type { Destination, Panel } from './panels.ts';
  import Sidebar from './Sidebar.svelte';
  import BalanceCard from './BalanceCard.svelte';
  import Inspector from './Inspector.svelte';

  let { snapshot, banner, onCurrency, controls, refreshWallet }: {
    refreshWallet: () => Promise<void> | undefined;
    controls?: WalletControls;
    snapshot: Snapshot; banner?: Snippet<[boolean?, boolean?]>; onCurrency?: (unit: Unit) => void;
  } = $props();
  const { t, settings } = display();
  const panelId = $props.id();
  let width = $state(window.innerWidth);
  let drawer = $state(false);
  const compact = $derived(width < 1100);
  const split = $derived(width >= 940);
  const slim = $derived(split && (compact ? !drawer : settings.collapsed));
  const overlay = $derived(compact && drawer);
  $effect(() => { if (!compact) drawer = false; });
  let main = $state<HTMLElement>();
  let page = $state<'Explorer' | 'Messages' | 'Mining' | 'Feed' | 'Staking'>();
  let staking = $state<Staking>();
  let community = $state<Community>();
  // A profile asked for from another page, shown once the feed is up.
  let pendingProfile = $state<string>();
  $effect(() => { if (community && pendingProfile) { community.profile(pendingProfile); pendingProfile = undefined; } });
  const feedMemory = new FeedMemory();
  let sharedPost = $state<number>();
  let mining = $state<Mining>();
  const miner = untrack(() => controls?.miner ? new MiningSession(controls.miner) : undefined);
  onMount(() => miner?.watch(() => page === 'Mining', () => settings.hidden));
  let messages = $state<Messages>();
  const mailbox = new Mailbox();
  function openMessages(target: MessageTarget) {
    if (sending) return;
    mailbox.notice = undefined;
    if (messages) void messages.navigate(target);
    else { mailbox.target = target; open('Messages'); }
  }
  provideMessages({ mailbox, open: openMessages, enabled: () => !!controls?.messages });
  $effect(() => {
    if (!mailbox.notice) return;
    const timer = setTimeout(() => mailbox.notice = undefined, 7000);
    return () => clearTimeout(timer);
  });
  $effect(() => {
    if (page !== 'Messages' && controls?.messages) return mailbox.watch(controls.messages);
  });
  let explorer = $state<Explorer>();
  let recipient = $state('');
  let sending = $state(false);
  let savedScroll = 0;

  export function refreshPage() {
    const active = community ?? messages ?? explorer ?? mining ?? staking;
    if (!active) return false;
    void active.refresh();
    // Mining also needs a fresh wallet snapshot for rewards and connectivity.
    return active !== mining;
  }

  async function leavePage() {
    page = undefined;
    drawer = false;
    await tick();
    if (main) main.scrollTop = savedScroll;
  }
  let input = $state<HTMLInputElement>();
  let searching = $state(false);
  let term = $state('');
  const query = $derived(term.trim());
  let party = $state<string>();
  let period = $state<Period>('All time');
  let tokenFilter = $state<Filter>('All');
  let unit = $state<Unit>('ORN');
  const choices = $derived<Asset[]>([
    { unit: 'ORN', balance: snapshot.overview.balance, entries: snapshot.entries },
    ...(snapshot.otherAssets ?? []),
  ]);
  const asset = $derived(choices.find(a => a.unit === unit) ?? choices[0]!);
  const canSend = $derived(asset.unit === 'ORN' && !!controls?.payments && !!snapshot.payment);
  const rows = $derived(indexActivity(asset.entries, snapshot.contacts));
  const filter = $derived(asset.unit === 'ORN' ? settings.filter : tokenFilter);
  const filtered = $derived.by(() => {
    if (settings.hidden) return [];
    const start = startOfPeriod(period);
    const includes = query ? activitySearch(query, asset.unit, t) : null;
    return rows.filter(row => row.time >= start && matches(row, filter)
      && (!party || row.counterparty === party) && (!includes || includes(row)));
  });

  function setFilter(next: Filter) {
    if (asset.unit === 'ORN') settings.filter = next;
    else tokenFilter = next;
  }

  function clearFilters() {
    setFilter('All');
    period = 'All time';
    party = undefined;
    endSearch();
  }

  function showParty(address: string) {
    clearFilters();
    party = address;
    panel = null;
    if (main) main.scrollTop = 0;
  }

  // Show an example of the split view only in the stand-alone preview.
  const first = untrack(() => import.meta.env.MODE !== 'desktop' && banner && split ? filtered.find(r => r.direction === 'sent')?.key : undefined);
  let key = $state(first);
  let panel = $state<Panel | null>(first ? 'Payment details' : null);
  const selected = $derived(filtered.find(row => row.key === key));
  const shown = $derived(panel === 'Payment details' && !selected ? null : panel);

  let lastPanel = $state<Panel>('Payment details');
  const restore = $derived(lastPanel === 'Payment details' && !filtered.length ? 'Notifications' : lastPanel);
  const toggleLabel = $derived(shown ? t('Close') : t('Open') + ' · ' + t(restore));
  let toggle = $state<HTMLButtonElement>();
  let inspector = $state<HTMLDivElement>();

  function closeInspector() {
    if (!shown || sending) return;
    lastPanel = shown;
    panel = null;
    if (inspector?.contains(document.activeElement)) {
      toggle?.focus({ preventScroll: true });
    }
  }

  function reset(next: Unit = 'ORN') {
    if (sending) return;
    recipient = '';
    unit = next;
    onCurrency?.(next);
    drawer = false;
    key = undefined;
    lastPanel = 'Payment details';
    panel = null;
    endSearch();
    period = 'All time';
    tokenFilter = 'All';
    party = undefined;
    if (main) main.scrollTop = 0;
  }

  function open(next: Destination) {
    if (sending) return;
    if (next === 'Send') {
      if (canSend) sendTo('');
      return;
    }
    drawer = false;
    if (next === 'Explorer' || next === 'Messages' || next === 'Mining' || next === 'Feed' || (next === 'Staking' && controls?.staking)) {
      if (next === page) {
        if (next === 'Explorer') explorer?.home();
        else if (next === 'Messages') messages?.home();
        else if (next === 'Feed') community?.home();
        return;
      }
      sharedPost = undefined;
      if (!page) savedScroll = main?.scrollTop ?? 0;
      page = next;
      return;
    }
    if (page) void leavePage();
    if (next === 'Payment details') {
      const row = selected ?? filtered[0];
      if (row) select(row);
      return;
    }
    if (next === 'Staking' || next === 'Your wallet') {
      if (asset.unit !== 'ORN') reset();
    }
    panel = next;
  }

  function sendTo(address: string) {
    if (sending || !controls?.payments || !snapshot.payment) return;
    drawer = false;
    if (page) void leavePage();
    if (unit !== 'ORN') reset();
    recipient = address;
    panel = 'Send';
  }

  function showReceipt(reference: string, address: string) {
    const row = rows.find(r => r.direction === 'sent' && r.reference === reference);
    if (row) select(row);
    else showParty(address);
  }

  function select(row: Row) {
    if (sending) return;
    if (!filtered.includes(row)) clearFilters();
    if (!split && !query) searching = false;
    key = row.key;
    panel = 'Payment details';
  }

  function togglePrivacy() {
    reset(asset.unit);
    settings.hidden = !settings.hidden;
  }

  function showMiningRewards() {
    savedScroll = 0;
    void leavePage();
    reset();
    clearFilters();
    setFilter('Mining');
  }

  async function search() {
    if (settings.hidden) return;
    drawer = false;
    if (!split) panel = null;
    searching = true;
    await tick();
    input?.select();
  }

  function endSearch() {
    term = '';
    searching = false;
  }

  function keyboard(event: KeyboardEvent) {
    if (sending) return;
    if (event.defaultPrevented || event.isComposing || event.target instanceof HTMLSelectElement) return;
    if (page) {
      if (overlay && event.key === 'Escape') drawer = false;
      else if (!overlay) (community ?? messages ?? explorer ?? mining ?? staking)?.keyboard(event);
      return;
    }
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      void search();
    } else if (event.key === 'Escape') {
      if (compact && drawer) drawer = false;
      else if (searching) endSearch();
      else if (shown) closeInspector();
      else if (party) party = undefined;
    } else if (split && (event.key === 'ArrowDown' || event.key === 'ArrowUp') &&
      event.target instanceof HTMLButtonElement && main?.contains(event.target) && event.target.hasAttribute('data-payment')) {
      const buttons = Array.from(main.querySelectorAll<HTMLButtonElement>('[data-payment]'));
      const next = buttons[buttons.indexOf(event.target) + (event.key === 'ArrowDown' ? 1 : -1)];
      event.preventDefault();
      next?.focus();
      next?.click();
    }
  }
</script>

<svelte:window bind:innerWidth={width} onkeydown={keyboard}/>
<div class="workspace" class:wide={!compact && !settings.collapsed} class:details={!page && !!shown && split} class:slim>
  {#if mailbox.notice && !sending}
    {@const notice = mailbox.notice}
    <button class="action message-alert" onclick={() => openMessages(notice)}><Bell size={14}/>{t('New message')}</button>
  {/if}
  {#if split || drawer}
    {#if overlay}<button class="backdrop" aria-label={t('Close')} onclick={() => drawer = false}></button>{/if}
    <div class="rail" class:overlay inert={sending}>
      <Sidebar messagesUnread={mailbox.unread} {snapshot} {slim} {controls} {miner} panel={page ?? shown} {open} reset={() => page ? leavePage() : reset()}
        close={() => { if (compact) drawer = false; else settings.collapsed = true; }}/>
    </div>
  {/if}

  {#snippet menu()}
    {#if slim || !split}
      <button class="icon" disabled={sending} aria-label={t('Open') + ' · ' + t('Wallet')} aria-expanded="false"
        title={t('Open') + ' · ' + t('Wallet')} onclick={() => { if (compact) drawer = true; else settings.collapsed = false; }}><PanelLeft size={17}/></button>
    {/if}
  {/snippet}

  {#if page}
    <div class="page" inert={overlay}>
      {#if page === 'Mining'}
        <Mining bind:this={mining} {menu} {banner} {snapshot} {miner} read={controls?.explore}
          exit={leavePage} rewards={showMiningRewards}/>
      {:else if page === 'Staking' && controls?.staking}
        <Staking bind:this={staking} {menu} {banner} stakes={controls.staking} {snapshot} picture={controls.community?.picture ?? controls.messages?.picture}
          exit={leavePage} {refreshWallet} message={controls.messages ? openMessages : undefined}
          profile={controls.community ? name => { pendingProfile = name; open('Feed'); } : undefined}
          explore={address => { open('Explorer'); void tick().then(() => explorer?.open({ kind: 'address', address })); }}
          openLink={controls.community ? url => { void controls.community?.request(null, { kind: 'open', url }); } : undefined}/>
      {:else if page === 'Feed' && controls?.community}
        <Community bind:this={community} {menu} {banner} client={controls.community} memory={feedMemory}
          initialPost={sharedPost} exit={leavePage} tip={() => tipWallet(controls, snapshot)} message={openMessages}
          explore={address => { open('Explorer'); void tick().then(() => explorer?.open({ kind: 'address', address })); }}/>
      {:else if page === 'Messages'}
        <Messages bind:this={messages} {mailbox} owner={snapshot.overview.address} names={Object.fromEntries((snapshot.wallets ?? []).map(w => [w.address, w.name]))} {menu} {banner} client={controls?.messages} exit={leavePage}
          openPost={controls?.community ? id => { open('Feed'); sharedPost = id; } : undefined}/>
      {:else}
        <Explorer bind:this={explorer} {menu} {banner} read={controls?.explore}
          contacts={settings.hidden ? undefined : snapshot.contacts} exit={leavePage}
          sendTo={!settings.hidden && controls?.payments && snapshot.payment ? sendTo : undefined}/>
      {/if}
    </div>
  {:else}
  <header data-tauri-drag-region inert={overlay}>
    {@render menu()}
    <CurrencyTabs {choices} active={asset.unit} {panelId} change={next => {
      if (sending) return;
      const restorePanel = shown;
      reset(next);
      if (restorePanel === 'Receive' || restorePanel === 'Contacts') open(restorePanel);
    }}/>
    <div class="spacer" data-tauri-drag-region></div>
    {@render banner?.()}
    {#if searching}
      <div class="field">
        <Search size={15}/>
        <input bind:this={input} aria-label={t('Search')} placeholder={t('Search')} bind:value={term}
          autocomplete="off" spellcheck="false" oninput={() => { if (main) main.scrollTop = 0; }}/>
        <button class="icon" aria-label={t('Clear')} onclick={endSearch}><X size={14}/></button>
      </div>
    {:else}
      <button class="icon find" disabled={settings.hidden || sending} aria-label={t('Search')} onclick={() => search()}>
        <Search size={15}/><span>{t('Search')}</span><kbd>{navigator.platform.includes('Mac') ? '⌘' : 'Ctrl'} K</kbd>
      </button>
    {/if}
    <button class="icon" disabled={sending} aria-label={t('Notifications')} onclick={() => open('Notifications')}><Bell size={16}/></button>
    <button bind:this={toggle} disabled={sending} class="icon toggle" aria-label={toggleLabel} title={toggleLabel}
      aria-expanded={!!shown} onclick={() => shown ? closeInspector() : open(restore)}>
      {#if shown}<PanelRightClose size={17}/>{:else}<PanelRightOpen size={17}/>{/if}
    </button>
  </header>

  <div role="tabpanel" id={panelId} aria-labelledby={panelId + '-' + asset.unit} inert={overlay}>
    <main bind:this={main} class:hidden={!split && !!shown} inert={sending}>
      <BalanceCard {asset} staked={snapshot.overview.staked} {open} {togglePrivacy} {canSend}
        pending={canSend && !!snapshot.payment?.pending}/>
      {#if !settings.hidden && asset.notice}
        <p class="notice" role="status">{asset.notice}</p>
      {/if}
      {#key asset.unit}
        <Activity unit={asset.unit} entries={filtered} unavailable={!!asset.notice || !!asset.incomplete} {select} {query} bind:period {filter} {setFilter} {clearFilters}
          {party} partyName={party ? snapshot.contacts?.[party] : undefined} clearParty={() => party = undefined}
          selected={shown === 'Payment details' ? selected?.key : undefined}/>
      {/key}
    </main>
    {#if shown}
      <div class="inspector" bind:this={inspector}>
        {#key shown}
          <Inspector panel={shown} {snapshot} unit={asset.unit} {rows} {selected} {select} {showParty} close={closeInspector}
            payments={canSend ? controls?.payments : undefined} {recipient} {sendTo} {showReceipt} {refreshWallet} bind:sending/>
        {/key}
      </div>
    {/if}
  </div>
  {/if}
</div>

<style>
  .workspace {
    --left: 0px; --right: 0px;
    height: 100%; display: grid; position: relative;
    grid-template: 50px minmax(0, 1fr) / var(--left) minmax(0, 1fr) var(--right);
  }
  .message-alert { position: absolute; right: 18px; top: 55px; z-index: 2; background: var(--panel); box-shadow: 0 8px 30px #0004; }
  .wide { --left: 224px; }
  .page { grid-area: 1 / 2 / -1 / -1; min-width: 0; min-height: 0; }
  .slim .page { grid-column-start: 1; --inset: 60px; }
  :global(.desktop) .workspace:not(.wide) .page { --traffic: 96px; }
  .slim { --left: 60px; }
  .slim .rail { grid-row-start: 2; }
  .slim header { grid-column-start: 1; padding-left: 15px; }
  .details { --right: 344px; }
  .toggle[aria-expanded="true"] { background: var(--selected); color: var(--ink); }
  .rail { grid-area: 1 / 1 / -1 / 2; min-height: 0; }
  .rail.overlay { position: absolute; width: min(250px, 90vw); height: 100%; z-index: 3; }
  .backdrop { position: absolute; inset: 0; background: #0006; z-index: 2; }
  [role="tabpanel"] {
    grid-area: 2 / 2 / 3 / -1; display: grid;
    grid-template: minmax(0, 1fr) / minmax(0, 1fr) var(--right);
  }
  main { grid-area: 1 / 1; overflow-y: auto; padding: 0 34px 36px; }
  .hidden { display: none; }
  .notice { margin-top: 16px; color: var(--dim); font-size: 13px; }
  .inspector { grid-area: 1 / 1; min-height: 0; }
  .details .inspector { grid-area: 1 / 2; }
  header, .field { display: flex; align-items: center; gap: 8px; }
  header { grid-area: 1 / 2 / 2 / -1; border-bottom: 1px solid var(--stroke); padding: 0 20px 0 26px; color: var(--dim); font-size: 13px; }
  :global(.desktop) .workspace:not(.wide) header { padding-left: 96px; }
  .spacer { flex: 1; align-self: stretch; }
  .find { font-weight: 450; }
  kbd { border: 1px solid var(--stroke); border-radius: 4px; padding: 1px 5px; font: 10px/1.45 system-ui; }
  .field { padding: 0 0 0 8px; border: 1px solid var(--stroke); border-radius: 6px; min-width: 0; }
  .field:focus-within { border-color: var(--accent); }
  input, input:focus-visible { width: 195px; min-width: 0; color: var(--ink); outline: none; }
  @media (max-width: 1190px) {
    main { padding-inline: 23px; }
    header { padding-inline: 13px; gap: 4px; }
    .details { --right: 310px; }
  }
  @media (max-width: 860px) {
    .find span, kbd { display: none; }
  }
  @media (max-width: 740px) {
    header { padding-inline: 6px; gap: 1px; }
    main { padding-inline: 18px; }
  }
  @media (max-width: 660px) {
    .workspace { grid-template-rows: 90px minmax(0, 1fr); }
    header { flex-wrap: wrap; row-gap: 0; }
    .field { flex: 1 1 0; }
    .spacer { flex: none; margin-left: auto; }
  }
</style>
