<script lang="ts" module>
  // The wallet chosen on the WalletConnect screen: the app starts over for it, back on that screen.
  let connecting = '';
</script>

<script lang="ts">
  import type { TransferTarget } from '../../services/portfolio.ts';
  import CurrencyTabs from '../home/CurrencyTabs.svelte';
  import { SolanaPages } from '../activity/solanaPages.svelte.ts';
  import SolanaMore from '../activity/SolanaMore.svelte';
  import Portfolio from '../home/Portfolio.svelte';
  // The iPhone app, designed for the phone instead of squeezed from the
  // desktop: one job per screen, a tab bar in thumb reach, the wallet as a
  // glanceable home, and Send / Receive / payment details as sheets that
  // rise from the bottom instead of a side pane. The desktop keeps
  // Workspace; everything below the shell (feed, chats, explorer, staking,
  // settings) is the same screens, filling the phone.
  import { onDestroy, onMount, tick, untrack, type Snippet } from 'svelte';
  import SolanaSwap from '../home/SolanaSwap.svelte';
  import SolanaAssets from '../home/SolanaAssets.svelte';
  import { networkOf } from '../home/panels.ts';
  import ArrowDownLeft from '@lucide/svelte/icons/arrow-down-left';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import Telescope from '@lucide/svelte/icons/telescope';
  import WalletConnect from '../walletconnect/WalletConnect.svelte';
  import Bell from '@lucide/svelte/icons/bell';
  import BookUser from '@lucide/svelte/icons/book-user';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import Chevrons from '@lucide/svelte/icons/chevrons-up-down';
  import Eye from '@lucide/svelte/icons/eye';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import History from '@lucide/svelte/icons/history';
  import Layers from '@lucide/svelte/icons/layers';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import ShieldUser from '@lucide/svelte/icons/shield-user';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import { haptic } from '../../platform.ts';
  import { flagLookalikes, refreshPeople, type SwapUnit } from '../../services/payments.ts';
  import { setupRobots } from '../../services/robots.ts';
  import type { Asset, Snapshot, Unit, WalletControls } from '../../services/wallet.ts';
  import { briefAmount, formatAmount } from '../../services/amount.ts';
  import { toUnits } from '../../services/staking.ts';
  import { ActivityProfiles, provideProfiles } from '../activity/profiles.ts';
  import Suspicious from '../activity/Suspicious.svelte';
  import { indexActivity, matches, type Filter, type Row } from '../activity/activity.ts';
  import ActivityRow from '../activity/ActivityRow.svelte';
  import { watching } from '../looks/known.svelte.ts';
  import Community from '../community/Community.svelte';
  import Notices from '../community/Notices.svelte';
  import { FeedMemory } from '../community/feed.svelte.ts';
  import { tipWallet } from '../community/tips.ts';
  import Explorer from '../explorer/Explorer.svelte';
  import Inspector from '../home/Inspector.svelte';
  import Mark from '../../components/Mark.svelte';
  import UnlockAddresses from '../../components/UnlockAddresses.svelte';
  import WalletMenu from '../home/WalletMenu.svelte';
  import Messages from '../messages/Messages.svelte';
  import { Mailbox, provideMessages, type MessageTarget } from '../messages/mailbox.svelte.ts';
  import Mining from '../miner/Mining.svelte';
  import { MiningSession } from '../miner/session.svelte.ts';
  import OrienTube from '../orientube/OrienTube.svelte';
  import Crew from '../crew/Crew.svelte';
  import Passport from '../passport/Passport.svelte';
  import StampAlerts from '../passport/StampAlerts.svelte';
  import { StampActivity } from '../passport/activity.svelte.ts';
  import { providePassport } from '../passport/context.ts';
  import type { Person } from '../../services/community.ts';
  import PhoneMore from './PhoneMore.svelte';
  import PhoneTabs, { type Tab } from './PhoneTabs.svelte';
  import { provideWalletSettings } from '../settings/navigation.ts';
  import Settings from '../settings/Settings.svelte';
  import Staking from '../staking/Staking.svelte';
  import { StakingSession } from '../staking/session.svelte.ts';
  import type { Identity } from '../account/account.svelte.ts';
  import type { Destination, Panel } from '../home/panels.ts';

  let { snapshot, controls, banner, refreshWallet, viewer, identity }: {
    identity?: Identity | null;
    viewer?: number;
    refreshWallet: () => Promise<void> | undefined;
    controls?: WalletControls;
    snapshot: Snapshot;
    banner?: Snippet<[boolean?, boolean?]>;
  } = $props();
  const view = display();
  const { t, format, settings } = view;
  const network = $derived(controls?.community && watching(controls.community));
  const chat = $derived(controls?.messages && watching(controls.messages));

  // Navigation: a tab, an optional page pushed from More, and a sheet.
  let book = $state.raw<{ owner?: number; member?: Person; exchange?: boolean; stamp?: string }>();
  if (untrack(() => controls?.community && !controls.community.offline)) {
    providePassport((member, exchange, stamp) => { book = { owner: viewer, member, exchange, stamp }; }, new StampActivity());
  }
  $effect(() => { if (book && book.owner !== viewer) book = undefined; });
  let crew = $state<Crew>();
  let tab = $state<Tab>('Wallet');
  let morePage = $state<'Crew' | 'OrienTube' | 'Contacts' | 'Mining' | 'Staking' | 'Settings'>();
  let sheet = $state<Panel>();
  let sending = $state(false);

  // Wallet home state.
  const owner = $derived(snapshot.overview.address);
  const account = $derived(snapshot.wallets?.find(w => w.address === owner));
  const canSwitch = $derived(!!controls && !!account && !settings.hidden);
  // WalletConnect's own list of wallets switches them the way the wallet menu does.
  const connectWallets = $derived((snapshot.wallets ?? []).map(({ address, name, icon }) => ({ address, name, icon: icon ?? undefined })));
  function connectAs(address: string) {
    if (address === snapshot.overview.address) return;
    connecting = address;
    haptic();
    controls?.choose(address);
  }
  const reconnect = connecting === untrack(() => snapshot.overview.address);
  connecting = '';
  onMount(() => { if (reconnect) wc?.manage(); });
  let unit = $state<Unit>('ORN');
  const choices = $derived<Asset[]>([
    { unit: 'ORN', balance: snapshot.overview.balance, entries: snapshot.entries },
    ...(snapshot.otherAssets ?? []),
  ]);
  const asset = $derived(choices.find(a => a.unit === unit) ?? choices[0]!);
  // ORN in sell orders have left the balance. They were listed on a computer: there is no Exchange page here.
  let inOrders = $state<string>();
  $effect(() => { void owner; inOrders = undefined; });
  $effect(() => {
    void owner; void snapshot.overview.balance; void snapshot.otherAssets?.find(a => a.unit === 'SOL')?.balance;
    const read = controls?.sellable;
    let current = true;
    read?.().then(({ locked }) => { if (current) inOrders = Number(toUnits(locked)) > 0 ? locked : undefined; }, () => {});
    return () => { current = false; };
  });
  const panelId = $props.id();
  let chain = $state<number>();
  let wc = $state<WalletConnect>();
  let portfolio = $state(false);
  $effect(() => { if (settings.hidden) { portfolio = false; chain = undefined; } });
  let swapping = $state(false);
  const transfers = $derived(controls?.payments?.transfers);
  // Same strip and same unlock as the desktop: one unlock covers every network.
  const addressesLocked = $derived(!snapshot.solanaAddress && !!transfers);
  async function unlockAddresses() {
    const wallet = owner;
    await transfers!.setup(wallet);
    if (owner === wallet) await refreshWallet();
  }
  // The USDT panel belongs to Solana: a swap from it pays USDT.
  const swapInput = $derived(chain === -1 ? 'USDT' : asset.unit);
  // USDT isn't one of the wallet's assets: the portfolio client reads its balance.
  const readUsdt = $derived.by(() => {
    const client = controls?.portfolio, wallet = owner;
    return client && snapshot.solanaAddress && !settings.hidden
      ? () => client.request<string>(wallet, { kind: 'solana_usdt' }) : undefined;
  });
  const swap = $derived(swapInput !== 'ORN' && transfers?.swap ? () => { swapping = true; } : undefined);
  $effect(() => { if (!swap || settings.hidden) swapping = false; });
  const canSend = $derived(!!controls?.payments && !!snapshot.payment &&
    (asset.unit === 'ORN' || !!controls.payments.transfers));
  const pending = $derived(asset.unit === 'ORN' && canSend && !!snapshot.payment?.pending);
  const cursor = $derived(asset.next);
  const activeUnit = $derived(asset.unit);
  const older = $derived(new SolanaPages(owner, activeUnit, cursor));
  const rows = $derived(indexActivity(flagLookalikes(
    older.entries.length ? [...asset.entries, ...older.entries] : asset.entries, snapshot, asset.unit), settings.hidden ? undefined : snapshot.contacts));
  let filter = $state<Filter>('All');
  let party = $state<string>();
  const suspicious = $derived(rows.filter(row => row.imitates));
  const filtered = $derived(settings.hidden ? [] : rows.filter(row => !row.imitates &&
    matches(row, asset.unit === 'ORN' ? filter : 'All') && (!party || row.counterparty === party)));
  const partyName = $derived(party ? snapshot.contacts?.[party] : undefined);
  let selectedKey = $state<string>();
  const selected = $derived(rows.find(row => row.key === selectedKey));
  const pageSize = 30;
  let limit = $state(pageSize);
  const visible = $derived(filtered.slice(0, limit));
  $effect(() => { void [filter, party, unit]; limit = pageSize; });
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));

  // People and looks, as Workspace sets them up for the screens below.
  const profiles = $derived(new ActivityProfiles(owner, controls));
  provideProfiles(() => profiles);
  $effect(() => { if (!settings.hidden && visible.length) profiles.lookup(visible); });
  $effect(() => {
    if (!settings.hidden && Object.keys(snapshot.contacts ?? {}).length) {
      untrack(() => void refreshPeople(controls?.payments, owner, refreshWallet, 1_800_000));
    }
  });
  onDestroy(setupRobots());

  const mailbox = new Mailbox();
  onDestroy(() => mailbox.stop());
  let messages = $state<Messages>();
  let community = $state<Community>();
  let explorer = $state<Explorer>();
  let tube = $state<OrienTube>();
  let staking = $state<Staking>();
  let settingsPanel = $state<Settings>();
  let mining = $state<Mining>();
  const feedMemory = new FeedMemory();
  const miner = untrack(() => controls?.miner ? new MiningSession(controls.miner) : undefined);
  onMount(() => miner?.watch(() => tab === 'More' && morePage === 'Mining', () => settings.hidden));
  const stakingSession = $derived(controls?.staking && new StakingSession(controls.staking, () => asset.entries, owner));

  function openMessages(target: MessageTarget) {
    if (sending) return;
    mailbox.notice = undefined;
    tab = 'Messages'; morePage = undefined; sheet = undefined;
    if (messages) void messages.navigate(target);
    else mailbox.target = target;
  }
  provideMessages({
    mailbox, open: openMessages, enabled: () => !!controls?.messages,
    wallet: () => ({ snapshot, payments: settings.hidden ? undefined : controls?.payments }),
    refreshWallet: () => refreshWallet(),
  });
  $effect(() => {
    if (!mailbox.notice) return;
    const timer = setTimeout(() => mailbox.notice = undefined, 7000);
    return () => clearTimeout(timer);
  });
  $effect(() => {
    if (tab !== 'Messages' && controls?.messages) return mailbox.watch(controls.messages);
  });

  let pendingProfile = $state<string>();
  $effect(() => { if (community && pendingProfile) { community.profile(pendingProfile); pendingProfile = undefined; } });
  let sharedPost = $state<number>();
  function showProfile(name: string) {
    if (!controls?.community) return;
    if (community && tab === 'Community') community.profile(name);
    else { pendingProfile = name; tab = 'Community'; morePage = undefined; }
  }
  // The Rays shop on one of its tabs (the sticker picker asks for Stickers), opened once the feed is up.
  let pendingShop = $state<{ tab: string }>();
  $effect(() => { if (community && pendingShop) { community.shop(pendingShop.tab); pendingShop = undefined; } });
  function showShop(shopTab: string) {
    if (!controls?.community) return;
    if (community && tab === 'Community') community.shop(shopTab);
    else { pendingShop = { tab: shopTab }; tab = 'Community'; morePage = undefined; }
  }
  let settingsSection = $state<string>();
  function manageWallets() { settingsSection = 'wallets'; tab = 'More'; morePage = 'Settings'; }
  provideWalletSettings(manageWallets);

  function openPanel(panel: Panel) {
    if (panel === 'Contacts') { tab = 'More'; morePage = 'Contacts'; sheet = undefined; return; }
    sheet = panel;
  }
  function sendTo(address: string) {
    if (sending || !controls?.payments || !snapshot.payment) return;
    recipient = address;
    sheet = 'Send';
  }
  let recipient = $state('');
  /** A page reached from More, or a sheet, by the shared destination words. */
  function open(to: Destination) {
    if (to === 'WalletConnect') { wc?.manage(); return; }
    if (sending) return;
    if (to === 'Send') { if (canSend) sendTo(''); return; }
    if (to === 'Explorer') { tab = 'Explorer'; morePage = undefined; return; }
    if (to === 'Messages' || to === 'Community' || to === 'More') { tab = to; morePage = undefined; sheet = undefined; return; }
    if (to === 'Crew' || to === 'OrienTube' || to === 'Mining' || to === 'Staking' || to === 'Settings' || to === 'Contacts') {
      if (to === 'Staking' && !controls?.staking) return;
      tab = 'More'; morePage = to; sheet = undefined; return;
    }
    if (to === 'Payment details') { const row = selected ?? filtered[0]; if (row) select(row); return; }
    sheet = to as Panel;
  }
  function select(row: Row) {
    if (sending) return;
    selectedKey = row.key;
    sheet = 'Payment details';
  }
  function showParty(address: string) {
    party = address;
    sheet = undefined;
    tab = 'Wallet'; morePage = undefined;
    walletScroll?.scrollTo({ top: 0 });
  }
  function showReceipt(reference: string, address: string) {
    const row = rows.find(r => r.direction === 'sent' && r.reference === reference);
    if (row) select(row); else showParty(address);
  }
  function switchChain(id: number, target?: TransferTarget) {
    if (sending) return;
    changeUnit('ORN');
    if (target) launchId++;
    start = target;
    chain = id;
  }
  function changeUnit(next: Unit) {
    if (sending) return;
    start = undefined;
    chain = undefined;
    if (next === unit) return;
    unit = next;
    filter = 'All'; party = undefined; selectedKey = undefined; limit = pageSize;
    walletScroll?.scrollTo({ top: 0 });
  }
  function togglePrivacy() { settings.hidden = !settings.hidden; }
  const balance = $derived(settings.hidden ? '••••••' : asset.balance === null ? '—' :
    formatAmount(asset.balance, false));
  const status = $derived(snapshot.overview.offline ? 'Offline' : snapshot.overview.quorum ? 'Connected'
    : snapshot.overview.balance === null ? 'Catching up' : 'Connecting');

  function backFromMore() {
    if (!crew?.back() && !tube?.back() && !staking?.back()) morePage = undefined;
    haptic();
  }
  function closeSheet() { if (!sending) { transfer?.close(); sheet = undefined; } }

  let walletScroll = $state<HTMLElement>();
  let switcher = $state<HTMLButtonElement>();
  let switching = $state(false);
  let shell = $state<HTMLElement>();

  function backButton() {
    return [...(shell?.querySelectorAll<HTMLButtonElement>('button') ?? [])]
      .find(button => button.getAttribute('aria-label') === t('Back') && !button.disabled && button.offsetParent);
  }
  // A swipe in from the left edge goes back, like iOS's own screens.
  function edgeStart(event: TouchEvent) {
    const touch = event.touches[0];
    edge = touch && event.touches.length === 1 && touch.clientX < 24 ? { x: touch.clientX, y: touch.clientY } : undefined;
  }
  let edge: { x: number; y: number } | undefined;
  function edgeEnd(event: TouchEvent) {
    const touch = event.changedTouches[0];
    const from = edge;
    edge = undefined;
    if (!from || !touch || touch.clientX - from.x < 60 || Math.abs(touch.clientY - from.y) > 50) return;
    if (shown) { closeSheet(); return; }
    if (morePage) { backFromMore(); return; }
    const back = backButton();
    if (back) { haptic(); back.click(); }
  }
  $effect(() => {
    if (!shell) return;
    const root = shell;
    root.addEventListener('touchstart', edgeStart, { passive: true });
    root.addEventListener('touchend', edgeEnd, { passive: true });
    return () => {
      root.removeEventListener('touchstart', edgeStart);
      root.removeEventListener('touchend', edgeEnd);
    };
  });

  function chooseTab(next: Tab) {
    if (sending) return;
    if (next === tab && !morePage && !sheet) {
      // Tapping the open tab goes back a level, or to the top of its list.
      if (next === 'Wallet') walletScroll?.scrollTo({ top: 0, behavior: 'smooth' });
      else if (next === 'Messages') messages?.home();
      else if (next === 'Community') community?.home();
      else if (next === 'Explorer') explorer?.home();
      return;
    }
    if (next !== 'More') morePage = undefined;
    tab = next;
    sheet = undefined;
  }
  let networkPanel = $state<Portfolio>();
  let start = $state<TransferTarget>();
  let launchId = $state(0);
  const transfer = $derived(networkPanel?.inspector());
  function refreshPage() {
    if (networkPanel) void networkPanel.refresh();
    if (settingsPanel && morePage === 'Settings') settingsPanel.refresh();
    else (community ?? messages ?? explorer ?? mining ?? staking)?.refresh?.();
    void refreshWallet();
  }
  function keyboard(event: KeyboardEvent) {
    if (book || sending || document.querySelector('dialog.wc-sheet[open]')) return;
    if (event.key === 'Escape') {
      if (shown) closeSheet();
      else if (morePage) backFromMore();
      else if (tab === 'WalletConnect') chooseTab('Wallet');
      return;
    }
    const active = tab === 'Messages' ? messages : tab === 'Community' ? community
      : tab === 'Explorer' ? explorer : morePage === 'Mining' ? mining
      : morePage === 'Staking' ? staking : undefined;
    active?.keyboard?.(event);
  }
  const chips: Filter[] = ['All', 'Payments', 'Rewards', 'Mining', 'Staking', 'Exchange'];
  const shown = $derived(transfer?.panel ?? (sheet === 'Payment details' && !selected ? undefined : sheet));
</script>

<svelte:window onkeydown={keyboard}/>

{#snippet navMenu()}
  {#if morePage}
    <button class="icon back" aria-label={t('Back')} title={t('Back')} onclick={backFromMore}><ChevronLeft size={20}/></button>
  {/if}
{/snippet}

{#if controls?.portfolio && !settings.hidden}
  {#key owner}
    {@const selected = owner}
    <WalletConnect bind:this={wc} mobile walletName={snapshot.walletName} wallets={connectWallets} switchWallet={canSwitch && !sending ? connectAs : undefined} navigate={() => chooseTab('WalletConnect')} current={() => !settings.hidden && owner === selected}
      request={data => controls!.portfolio!.request(selected, data)}/>
  {/key}
{/if}
{#if portfolio && controls?.portfolio && !settings.hidden}
  {#key owner}
    <Portfolio {snapshot} {inOrders} client={controls.portfolio} close={() => portfolio = false}
      launch={target => { portfolio = false; switchChain(target.chain, target); }}
      select={(next, action) => {
        portfolio = false;
        changeUnit(next);
        if (action) open(action);
      }}/>
  {/key}
{/if}
{#if swapping && transfers?.swap && swapInput !== 'ORN' && !settings.hidden}
  {#key owner}
    <SolanaSwap {owner} initial={swapInput as SwapUnit} {choices} client={transfers.swap}
      usdt={readUsdt} setup={addressesLocked ? unlockAddresses : undefined}
      openLink={controls?.community ? url => controls!.community!.request(null, { kind: 'open', url }) : undefined}
      {refreshWallet} close={() => swapping = false}/>
  {/key}
{/if}
{#if network && !network.offline}
  {#key viewer}
    {#if viewer}
      <div class="stamp-alerts"><StampAlerts {viewer} client={network} paused={!!book || sending || portfolio || swapping || !!shown}/></div>
    {/if}
    {#if book && book.owner === viewer}
      <Passport {viewer} {identity} member={book.member} exchange={book.exchange} stamp={book.stamp}
        name={identity?.name ?? ''} client={network} close={() => book = undefined}
        viewProfile={name => { book = undefined; showProfile(name); }}/>
    {/if}
  {/key}
{/if}
<div class="phone-app" bind:this={shell} inert={portfolio || swapping || !!book}>
  {#if mailbox.notice && !sending}
    {@const notice = mailbox.notice}
    <button class="action message-alert" onclick={() => openMessages(notice)}><Bell size={14}/>{t('New message')}</button>
  {/if}

  <main class="screen">
    {#if tab === 'Wallet'}
      <div class="wallet" bind:this={walletScroll}>
        <header class="top" data-sticky-header>
          <button bind:this={switcher} class="switcher" disabled={sending}
            aria-haspopup={canSwitch ? 'dialog' : undefined} aria-expanded={canSwitch ? switching : undefined}
            onclick={() => { if (canSwitch) switching = !switching; else openPanel('Your wallet'); }}>
            {#if !settings.hidden && account?.icon}<span aria-hidden="true">{account.icon}</span>{:else}<Mark size={19}/>{/if}
            <strong>{!settings.hidden && snapshot.walletName || t('Your wallet')}</strong>
            {#if canSwitch}<Chevrons size={14}/>{/if}
          </button>
          <div class="grow"></div>
          <button class="icon" disabled={sending} aria-label={t('Explorer')} onclick={() => chooseTab('Explorer')}><Telescope size={17}/></button>
          {#if controls?.community && viewer}
            {#key viewer}
              <Notices client={network!} {viewer} picture={profiles.picture} disabled={sending}
                message={openMessages} profile={showProfile} post={id => { sharedPost = id; tab = 'Community'; morePage = undefined; }}
                stake={controls.staking ? () => open('Staking') : undefined}/>
            {/key}
          {/if}
          <button class="icon" aria-label={t(settings.hidden ? 'Show balance' : 'Hide balance')} onclick={togglePrivacy}>
            {#if settings.hidden}<EyeOff size={17}/>{:else}<Eye size={17}/>{/if}
          </button>
          <button class="icon" aria-label={t('Refresh')} onclick={refreshPage}><Refresh size={16}/></button>
        </header>
        {#if switching && controls && canSwitch && switcher}
          <WalletMenu {snapshot} {controls} trigger={switcher} slim={false} close={() => switching = false}/>
        {/if}

        <div class="network-strip">
          <CurrencyTabs {choices} active={asset.unit} {panelId} change={changeUnit} {chain}
            switchChain={controls?.portfolio && !settings.hidden ? switchChain : undefined}/>
          {#if controls?.portfolio && !settings.hidden}
            <button class="icon portfolio" aria-haspopup="dialog" aria-label={t('Portfolio')} disabled={sending} onclick={() => portfolio = true}><Layers size={17}/></button>
          {/if}
        </div>
        <div id={panelId} role="tabpanel" aria-labelledby={panelId + '-' + (chain === -1 ? 'SOL' : chain ?? networkOf(asset.unit))}>
        {#if chain !== undefined && controls?.portfolio && !settings.hidden}
        {#key owner + '/' + chain + '/' + launchId}
          <Portfolio bind:this={networkPanel} inspect bind:sending bind:start {snapshot} {swap} client={controls.portfolio} tab={chain} privacy={togglePrivacy}
            close={() => chain = undefined} select={(next, action) => {
              changeUnit(next);
              if (action) open(action);
            }}/>
        {/key}
      {:else}
        <section class="balance" aria-label={t('Balance')}>
          <p class="label">{t('Available balance')}</p>
          <button class="amount" class:long={balance.length > 13}
            disabled={settings.hidden || asset.balance === null}
            aria-pressed={view.expanded} onclick={() => view.expanded = !view.expanded}>
            {balance.split('.')[0]}{#if balance.includes('.')}<span>.{balance.split('.')[1]}</span>{/if}<small>{asset.unit}</small>
          </button>
          <div class="pills">
            {#if !settings.hidden && asset.unit === 'ORN' && snapshot.overview.staked}
              <button class="pill" onclick={() => open('Staking')}>
                <Layers size={14}/>{snapshot.overview.staked} {t('ORN staked')}
              </button>
            {/if}
            {#if !settings.hidden && asset.unit === 'ORN' && inOrders}
              <span class="pill"><ArrowLeftRight size={14}/>{format('{0} ORN in sell orders', briefAmount(inOrders, view.expanded))}</span>
            {/if}
            <button class="pill" onclick={() => { tab = 'Explorer'; morePage = undefined; }}>
              <i class:ok={snapshot.overview.quorum} aria-hidden="true"></i>{t(status)}
            </button>
            {#if pending && !settings.hidden}
              <span class="pill dim">{t('Pending')}</span>
            {/if}
          </div>
          {#if networkOf(asset.unit) === 'SOL'}
            <SolanaAssets {choices} {swap} active={asset.unit} change={changeUnit} client={controls?.portfolio}
              owner={snapshot.overview.address} address={snapshot.solanaAddress}
              usdt={controls?.portfolio && !settings.hidden ? () => switchChain(-1) : undefined}/>
          {/if}
        </section>

        <nav class="quick" aria-label={t('Wallet')}>
          <button class="primary" disabled={!canSend} onclick={() => sendTo('')}>
            <span class="disc"><ArrowUpRight size={21}/></span>{t('Send')}
          </button>
          <button onclick={() => openPanel('Receive')}>
            <span class="disc"><ArrowDownLeft size={21}/></span>{t('Receive')}
          </button>
          <button onclick={() => openPanel('Contacts')}>
            <span class="disc"><BookUser size={21}/></span>{t('Contacts')}
          </button>
          <button disabled={!controls?.staking} onclick={() => open('Staking')}>
            <span class="disc"><ShieldUser size={21}/></span>{t('Staking')}
          </button>
        </nav>

        {#if !settings.hidden && networkOf(asset.unit) === 'SOL' && addressesLocked}
          <div class="locked"><UnlockAddresses unlock={unlockAddresses}/></div>
        {/if}

        <section class="activity" aria-labelledby="phone-activity-title">
          <div class="activity-head">
            <h2 id="phone-activity-title">{t('Activity')}{#if (party || filter !== 'All') && !settings.hidden}<span>{filtered.length}</span>{/if}</h2>
            {#if party}
              <button class="ui-chip party on" onclick={() => party = undefined} title={party}>
                <span>{partyName ? partyName + ' · ' : ''}{party.length > 24 ? party.slice(0, 8) + '…' + party.slice(-6) : party}</span><X size={12}/>
              </button>
            {/if}
          </div>
          {#if !settings.hidden}
            <div class="chips" role="group" aria-label={t('Filter')}>
              {#each chips as chip (chip)}
                <button class="ui-chip" aria-pressed={filter === chip} onclick={() => filter = chip}>{t(chip)}</button>
              {/each}
            </div>
          {/if}
          {#if settings.hidden}
            <div class="empty"><EyeOff size={23}/><button class="action" onclick={() => settings.hidden = false}>{t('Show balance')}</button></div>
          {:else if visible.length || suspicious.length}
            {#if suspicious.length}
              <Suspicious count={suspicious.length}>
                {#each suspicious as entry (entry.key)}
                  <ActivityRow {entry} {clock} unit={asset.unit} {select}
                    selected={shown === 'Payment details' && entry.key === selectedKey}/>
                {/each}
              </Suspicious>
            {/if}
            {#each visible as entry (entry.key)}
              <ActivityRow entry={profiles.identify(entry)} {clock} unit={asset.unit} {select}
                selected={shown === 'Payment details' && entry.key === selectedKey}/>
            {/each}
            {#if limit < filtered.length}
              <button class="action more" onclick={() => limit += pageSize}>{t('Show more')}</button>
            {/if}
          {:else}
            <div class="empty"><History size={23}/>{t(asset.notice ? 'Not available' : party || filter !== 'All' || older.next ? 'No results' : 'No payments yet')}</div>
          {/if}
          {#if !settings.hidden && limit >= filtered.length}<SolanaMore pages={older} client={controls?.portfolio}/>{/if}
        </section>
        {/if}
        </div>
      </div>
    {:else if tab === 'Messages'}
      <Messages bind:this={messages} {mailbox} community={network} feedMemory={feedMemory} viewProfile={showProfile}
        tip={() => tipWallet(controls, snapshot)}
        owner={snapshot.overview.address}
        names={Object.fromEntries((snapshot.wallets ?? []).map(w => [w.address, w.name]))}
        menu={navMenu} {banner} client={chat} exit={() => tab = 'Wallet'}
        openShop={controls?.community ? showShop : undefined}
        openPost={controls?.community ? id => { sharedPost = id; tab = 'Community'; morePage = undefined; } : undefined}/>
    {:else if tab === 'Community' && controls?.community}
      <Community bind:this={community} menu={navMenu} {banner} client={network!} memory={feedMemory}
        initialPost={sharedPost} exit={() => tab = 'Wallet'} editProfile={() => { tab = 'More'; settingsSection = 'profile'; morePage = 'Settings'; }} tip={() => tipWallet(controls, snapshot)}
        message={openMessages}
        explore={address => { tab = 'Explorer'; morePage = undefined; void tick().then(() => explorer?.open({ kind: 'address', address })); }}/>
    {:else if tab === 'WalletConnect'}
      {#if wc}
        {@const content = wc.page()}
        {@render content(navMenu, banner)}
      {:else}
        <button class="action" onclick={() => chooseTab('Wallet')}>{t('Back')}</button>
      {/if}
    {:else if tab === 'Explorer'}
      <Explorer bind:this={explorer} menu={navMenu} {banner} read={controls?.explore} validators={controls?.staking?.validators} picture={profiles.picture}
        contacts={settings.hidden ? undefined : snapshot.contacts} exit={() => tab = 'Wallet'}
        sendTo={!settings.hidden && controls?.payments && snapshot.payment ? sendTo : undefined}/>
    {:else}
      {#if morePage === 'Contacts'}
        <div class="page">
          <Inspector {profiles} panel="Contacts" {snapshot} unit={asset.unit} {rows} {selected} {select} {showParty}
            close={backFromMore} payments={controls?.payments} {recipient}
            sendTo={canSend ? sendTo : undefined} {showReceipt} {refreshWallet} bind:sending/>
        </div>
      {:else if morePage === 'Crew' && network}
        {#key viewer}
          <Crew bind:this={crew} client={network} {viewer} menu={navMenu} {banner}
            signIn={() => { settingsSection = 'profile'; morePage = 'Settings'; }}/>
        {/key}
      {:else if morePage === 'OrienTube'}
        {#key viewer}
          <OrienTube bind:this={tube} {viewer} menu={navMenu} {banner} signIn={() => { settingsSection = 'profile'; morePage = 'Settings'; }}/>
        {/key}
      {:else if morePage === 'Mining'}
        <Mining bind:this={mining} menu={navMenu} {banner} {snapshot} {miner} read={controls?.explore}
          exit={backFromMore} editProfile={() => { settingsSection = 'profile'; morePage = 'Settings'; }} rewards={() => { tab = 'Wallet'; morePage = undefined; filter = 'Mining'; }}/>
      {:else if morePage === 'Staking' && controls && stakingSession}
        {#key stakingSession}
          <Staking bind:this={staking} menu={navMenu} {banner} session={stakingSession} {snapshot}
            picture={controls.community?.picture ?? controls.messages?.picture}
            exit={backFromMore} {refreshWallet} account={identity === null ? null : viewer} message={controls.messages ? openMessages : undefined}
            profile={controls.community ? showProfile : undefined}
            explore={address => { tab = 'Explorer'; morePage = undefined; void tick().then(() => explorer?.open({ kind: 'address', address })); }}
            openLink={controls.community ? url => controls.community!.request(null, { kind: 'open', url }) : undefined}/>
        {/key}
      {:else if morePage === 'Settings'}
        <Settings bind:this={settingsPanel} {identity} menu={navMenu} {banner} service={controls?.settings} community={network}
          {snapshot} {controls} {refreshWallet} bind:section={settingsSection}/>
      {:else}
        <PhoneMore {viewer} {snapshot} {controls} {miner} {open} {banner}/>
      {/if}
    {/if}
  </main>

  {#if shown && tab !== 'More'}
    <div class="scrim" onclick={closeSheet} aria-hidden="true"></div>
    <div class="sheet" class:tall={shown === 'Send'} role="dialog" aria-modal="true" aria-label={t(shown)}>
      <span class="handle" aria-hidden="true"></span>
      <Inspector {transfer} {profiles} panel={shown} {snapshot} unit={asset.unit} {rows} {selected} {select} {showParty}
        close={closeSheet} payments={controls?.payments} {recipient}
        sendTo={canSend ? sendTo : undefined} {showReceipt} {refreshWallet} bind:sending/>
    </div>
  {/if}

  {#if !sending}
    <PhoneTabs connect={wc ? () => wc?.manage() : undefined} current={tab} unread={mailbox.unread} choose={chooseTab}/>
  {/if}
</div>

<style>
  .network-strip { display: flex; align-items: stretch; overflow-x: auto; scrollbar-width: none; overscroll-behavior-x: contain; }
  .network-strip :global(.network-tabs) { flex: none; order: 0; max-width: none; overflow: visible; }
  .network-strip .portfolio { flex: 0 0 52px; color: var(--dim); }
  .wallet :global(.network) { padding-inline: 16px; }

  .stamp-alerts { position: fixed; inset: auto 16px calc(94px + env(safe-area-inset-bottom)); z-index: 9; }
  .phone-app { position: relative; height: 100%; display: grid; grid-template-rows: minmax(0, 1fr); overflow: hidden; }
  .screen { min-height: 0; min-width: 0; position: relative; }
  .screen :global(> *) { height: 100%; }
  .grow { flex: 1; }
  .message-alert { position: absolute; right: 16px; top: calc(12px + env(safe-area-inset-top)); z-index: 6;
    background: var(--panel); box-shadow: 0 8px 30px #0004; }

  /* Wallet home: one scrolling page of grouped cards, 16pt margins. */
  .wallet { height: 100%; overflow-y: auto; overscroll-behavior: contain; padding-bottom: calc(96px + env(safe-area-inset-bottom)); }
  .top { display: flex; align-items: center; gap: 4px; padding: 10px 8px 2px 10px; z-index: 3; }
  .switcher { min-width: 0; display: flex; align-items: center; gap: 8px; min-height: 44px; max-width: 62%; padding: 0 10px 0 6px;
    color: var(--ink); border-radius: 12px; }
  .switcher span { font-size: 19px; }
  .switcher strong { font-size: 16px; font-weight: 600; letter-spacing: -.02em; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  /* The balance is the hero: big figures over a soft sunrise glow. */
  .balance { position: relative; padding: 22px 16px 4px; overflow: clip; }
  .balance::before { content: ''; position: absolute; inset: -40% -10% auto; height: 340px; pointer-events: none;
    background: radial-gradient(ellipse 62% 100% at 18% 0%, #ffbd5038, #ff6f9114 55%, transparent 78%); }
  .balance .label { position: relative; color: var(--dim); font-size: 13px; font-weight: 500; letter-spacing: .01em; }
  .amount { position: relative; display: block; text-align: left; max-width: 100%; font-size: 44px; font-weight: 550;
    line-height: 1.15; letter-spacing: -.04em; font-variant-numeric: tabular-nums; margin: 4px 0 12px; }
  .amount:disabled { opacity: 1; cursor: default; }
  .amount span { color: var(--quiet); }
  .amount.long { font-size: 32px; }
  .amount small { font-size: 19px; letter-spacing: -.018em; color: var(--dim); font-weight: 480; margin-left: 9px; }
  .pills { position: relative; display: flex; flex-wrap: wrap; gap: 8px; }
  .pill { display: inline-flex; align-items: center; gap: 6px; min-height: 34px; padding: 0 13px; border-radius: 17px;
    border: 1px solid var(--stroke); background: var(--surface); color: var(--dim); font-size: 13px; font-weight: 540;
    font-variant-numeric: tabular-nums; }
  .pill:active { background: var(--selected); }
  .pill i { width: 8px; height: 8px; border-radius: 50%; background: var(--dim); }
  .pill i.ok { background: var(--good); }
  .pill.dim { color: var(--quiet); }

  /* Four round actions in the thumb row. */
  .quick { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; padding: 20px 12px 6px; }
  .quick button { display: flex; flex-direction: column; align-items: center; gap: 7px; min-height: 76px; padding-top: 4px;
    font-size: 13.5px; font-weight: 560; color: var(--ink); }
  .quick .disc { display: grid; place-items: center; width: 54px; height: 54px; border-radius: 50%;
    background: var(--surface); border: 1px solid var(--stroke); color: var(--ink); }
  .quick button.primary .disc { background: var(--accent); border-color: transparent; color: var(--background); }
  .quick button:disabled { opacity: .45; }
  .quick button:active:not(:disabled) .disc { transform: scale(.94); }
  .quick .disc { transition: transform .12s ease-out; }

  /* Activity: title, filter chips, then the rows. */
  .activity { container: activity / inline-size; padding: 14px 16px 0; }
  .locked { --gutter: 16px; padding: 0 var(--gutter); }
  .activity-head { display: flex; align-items: center; gap: 10px; min-height: 40px; }
  .activity-head h2 { font-size: 20px; font-weight: 650; letter-spacing: -.02em; margin-right: auto; }
  .activity-head h2 span { color: var(--dim); font-weight: 440; font-size: 14px; margin-left: 8px; font-variant-numeric: tabular-nums; }
  .chips { display: flex; gap: 8px; overflow-x: auto; padding: 6px 0 12px; scrollbar-width: none; }
  .chips::-webkit-scrollbar { display: none; }
  .chips .ui-chip { flex: none; padding-inline: 15px; }
  .party span { max-width: 55vw; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .activity :global(.empty) { min-height: 150px; }
  .activity .more { display: block; margin: 18px auto 4px; min-height: 44px; padding: 0 20px; border-radius: 12px; }

  .page { height: 100%; min-height: 0; }
  .page :global(aside) { border-left: none; --gutter: 16px; background: none; }

  /* Sheets rise from the bottom over a dim scrim, with a grab handle. */
  .scrim { position: absolute; inset: 0; z-index: 5; background: #0007; }
  .sheet { position: absolute; left: 0; right: 0; bottom: 0; z-index: 6; height: min(88dvh, 760px); display: flex; flex-direction: column;
    background: var(--background); border-radius: 22px 22px 0 0; border-top: 1px solid var(--stroke);
    box-shadow: 0 -12px 44px #0006; overflow: hidden; animation: rise .28s cubic-bezier(.32,.72,.24,1); }
  .sheet.tall { height: min(94dvh, 860px); }
  .sheet .handle { flex: none; width: 38px; height: 5px; border-radius: 3px; background: var(--quiet); opacity: .55;
    margin: 8px auto 0; }
  .sheet :global(aside) { flex: 1; min-height: 0; border-left: none; --gutter: 16px; background: none; padding-top: 2px; }
  @keyframes rise { from { transform: translateY(48px); opacity: .4; } }
  @media (prefers-reduced-motion: reduce) { .sheet { animation: none; } .quick .disc { transition: none; } }
</style>
