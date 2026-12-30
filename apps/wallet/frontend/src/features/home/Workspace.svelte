<script lang="ts" module>
  // The wallet chosen on the WalletConnect screen: the app starts over for it, back on that screen.
  let connecting = '';
</script>

<script lang="ts">
  import { SolanaPages } from '../activity/solanaPages.svelte.ts';
  import SolanaMore from '../activity/SolanaMore.svelte';
  import type { TransferTarget } from '../../services/portfolio.ts';
  import Portfolio from '../home/Portfolio.svelte';
  import Layers from '@lucide/svelte/icons/layers';
  import type { Identity } from '../account/account.svelte.ts';
  import { onDestroy, onMount, tick, untrack, type Snippet } from 'svelte';
  import { provideWalletSettings } from '../settings/navigation.ts';
  import Telescope from '@lucide/svelte/icons/telescope';
  import Bell from '@lucide/svelte/icons/bell';
  import BookUser from '@lucide/svelte/icons/book-user';
  import PanelLeft from '@lucide/svelte/icons/panel-left';
  import type { Asset, Snapshot, Unit, WalletControls } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import { flagLookalikes, refreshPeople, type SwapCoin, type SwapUnit } from '../../services/payments.ts';
  import SolanaSwap from './SolanaSwap.svelte';
  import SolanaAssets from './SolanaAssets.svelte';
  import { networkOf } from './panels.ts';
  import CurrencyTabs from './CurrencyTabs.svelte';
  import Activity from '../activity/Activity.svelte';
  import { ActivityProfiles, provideProfiles } from '../activity/profiles.ts';
  import { setupRobots } from '../../services/robots.ts';
  import { indexActivity, matches, startOfPeriod, type Filter, type Period, type Row } from '../activity/activity.ts';
  import Apps from '../apps/Apps.svelte';
  import Orienverse from '../orienverse/Orienverse.svelte';
  import { clearBanners, warmBanners } from '../collectables/catalog.svelte.ts';
  import OrienTube from '../orientube/OrienTube.svelte';
  import { uploads } from '../orientube/uploads.svelte.ts';
  import Collectables from '../collectables/Collectables.svelte';
  import Community from '../community/Community.svelte';
  import Notices from '../community/Notices.svelte';
  import TradeAlert from '../exchange/TradeAlert.svelte';
  import { tipWallet } from '../community/tips.ts';
  import { LastShown } from '../../services/lastShown.ts';
  import { FeedMemory } from '../community/feed.svelte.ts';
  import { NewPosts } from '../community/newPosts.svelte.ts';
  import { Mailbox, provideMessages, type MessageTarget } from '../messages/mailbox.svelte.ts';
  import Messages from '../messages/Messages.svelte';
  import Explorer from '../explorer/Explorer.svelte';
  import Mining from '../miner/Mining.svelte';
  import Staking from '../staking/Staking.svelte';
  import Exchange from '../exchange/Exchange.svelte';
  import { ExchangeSession } from '../exchange/session.svelte.ts';
  import { StakingSession, unstakeFrom, unstakingFrom } from '../staking/session.svelte.ts';
  import Settings from '../settings/Settings.svelte';
  import { MiningSession } from '../miner/session.svelte.ts';
  import type { Destination, Panel } from './panels.ts';
  import { NewOrders } from '../exchange/newOrders.svelte.ts';
  import type { BoardOffer } from '../exchange/share.ts';
  import Exchanges from '../exchange/Others.svelte';
  import Sidebar from './Sidebar.svelte';
  import MembersPage from './MembersPage.svelte';
  import Dashboard from '@lucide/svelte/icons/layout-dashboard';
  import Flag from '@lucide/svelte/icons/flag';
  import BalanceCard from './BalanceCard.svelte';
  import Worth from './Worth.svelte';
  import Inspector from './Inspector.svelte';
  import PieceViewer from '../collectables/Viewer.svelte';
  import { chatOf, sendPicture, setSharing, type Piece } from '../collectables/share.ts';
  import type { CollectableRow } from '../../services/community.ts';
  import EmojiZoom from '../../components/EmojiZoom.svelte';
  import Mark from '../../components/Mark.svelte';
  import UnlockAddresses from '../../components/UnlockAddresses.svelte';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import Chevrons from '@lucide/svelte/icons/chevrons-up-down';
  import Nexus from '../nexus/Nexus.svelte';
  import Crew from '../crew/Crew.svelte';
  import { NexusSession } from '../nexus/session.svelte.ts';
  import WalletConnect from '../walletconnect/WalletConnect.svelte';
  import WalletMenu from './WalletMenu.svelte';
  import PhoneTabs, { type Tab } from '../phone/PhoneTabs.svelte';
  import PhoneMore from '../phone/PhoneMore.svelte';
  import { haptic, phone, portal } from '../../platform.ts';
  import { watching } from '../looks/known.svelte.ts';

  let { snapshot, banner, onCurrency, controls, refreshWallet, profileSaved, viewer, identity, onpage, signIn }: {
    /** The website's own sign-in, over the page, in the Portal. */
    signIn?: () => void;
    /** The Portal keeps the open page in its address. */
    onpage?: (page: string | undefined) => void;
    identity?: Identity | null;
    viewer?: number;
    refreshWallet: () => Promise<void> | undefined; profileSaved?: () => void;
    controls?: WalletControls;
    snapshot: Snapshot; banner?: Snippet<[boolean?, boolean?, Snippet?]>; onCurrency?: (unit: Unit) => void;
  } = $props();
  const { t, settings } = display();
  // Every answer from Orien Network leaves the looks it carries for the places that lack them.
  const network = $derived(controls?.community && watching(controls.community));
  const chat = $derived(controls?.messages && watching(controls.messages));
  let shared = $state.raw<{ piece: Piece; buy?: CollectableRow; viewer?: number }>();
  let pieceIndex = $state<number>();
  setSharing({
    get viewer() { return viewer; },
    get client() { return network; },
    open(piece, buy) { shared = { piece, buy, viewer }; pieceIndex = 0; },
    watch: watchVideo,
    creator: visitCreator,
    get offers() { const market = controls?.exchanges?.orien; return market && ((path: string) => market.market(path)); },
    get trade() { return exchangeSession && !phone ? tradeOffer : undefined; },
    get apps() { return controls?.apps; },
    get openApp() { return controls?.apps && !phone ? viewApp : undefined; },
    async send(destination, body, clientId, picture) {
      if (!network || !viewer) throw 'signed-out';
      if (picture) return sendPicture(network, chat, viewer, destination, body, clientId, picture);
      if (destination === 'community') return network.request(viewer, { kind: 'publish', post: { body } });
      if (!chat) throw 'unavailable';
      return chat.send({ viewer, chat: chatOf(destination), body, clientId });
    },
    async people(name) {
      if (!viewer) throw 'signed-out';
      if (!chat) throw 'unavailable';
      return (await chat.people(viewer, name)).people.filter(p => p.id !== viewer);
    },
  });
  $effect(() => { if (shared?.viewer !== viewer) pieceIndex = undefined; });
  let wc = $state<WalletConnect>();
  const panelId = $props.id();
  let width = $state(window.innerWidth);
  let drawer = $state(false);
  let showExchanges = $state(false);
  // The iPhone has a tab bar at the bottom instead of the sidebar, and every
  // panel takes the whole screen.
  const compact = $derived(phone || width < 1100);
  const split = $derived(!phone && width >= 940);
  const slim = $derived(split && (compact ? !drawer : settings.collapsed));
  const overlay = $derived(compact && drawer);
  $effect(() => { if (!compact) drawer = false; });
  let main = $state<HTMLElement>();
  let shell = $state<HTMLDivElement>();
  let apps = $state<Apps>();
  // This wallet may have been opened to unstake from one validator.
  let unstaking = $state(untrack(() => unstakingFrom(snapshot.overview.address)));
  let page = $state<'Nexus' | 'WalletConnect' | 'Apps' | 'Explorer' | 'Messages' | 'Mining' | 'Community' | 'Crew' | 'Orienverse' | 'OrienTube' | 'Collectables' | 'Staking' | 'Exchange' | 'Settings' | 'More' | undefined>(portal ? 'Community' : untrack(() => unstaking) ? 'Staking' : undefined);
  // The Portal has no wallet to come back to: Community is its first page.
  const home = portal ? 'Community' : undefined;
  const rooms: readonly string[] = ['Nexus', 'Messages', 'Community', 'Crew', 'Orienverse', 'OrienTube', 'Collectables', 'Settings'];
  $effect(() => onpage?.(page));
  /** Opens a page by its name in the address; false when there is none. */
  export function visit(name: string) {
    const next = rooms.find(room => room.toLowerCase() === name.toLowerCase());
    if (next && next !== page) open(next as Destination);
    return !!next;
  }
  let world = $state<Orienverse>();
  $effect(() => {
    if (!network || !viewer) return;
    warmBanners(network, viewer);
    return clearBanners;
  });
  let tube = $state<OrienTube>();
  // A shared video being watched, and the page it was opened from.
  let tubeStart = $state.raw<{ id?: string; from: typeof page; chat?: MessageTarget; name?: string }>();
  // A creator's page asked for from their profile, shown once OrienTube is up.
  let pendingCreator = $state<string>();
  $effect(() => { if (tube && pendingCreator) { tube.visit(pendingCreator); pendingCreator = undefined; } });
  $effect(() => { if (page !== 'OrienTube') tubeStart = undefined; });
  function watchVideo(id: string, chat?: MessageTarget) {
    const from = page;
    if (from === 'OrienTube') { void tube?.watch(id); return; }
    // Another video may still be playing in the corner.
    const playing = tube;
    open('OrienTube');
    if (page !== 'OrienTube') return;
    tubeStart = { id, from, chat };
    void playing?.watch(id);
  }
  function visitCreator(name: string) {
    const from = page;
    open('OrienTube');
    if (page !== 'OrienTube') return;
    tubeStart = { from, name };
    pendingCreator = name;
  }
  function leaveTube() {
    const back = tubeStart;
    // Back to the chat it was shared in.
    if (back?.from === 'Messages' && back.chat) openMessages(back.chat);
    else if (back?.name) showProfile(back.name);
    else if (back?.from) open(back.from);
    else void leavePage();
  }
  let collectables = $state<Collectables>();
  let exchange = $state<Exchange>();
  let staking = $state<Staking>();
  let community = $state<Community>();
  let crewPage = $state<Crew>();
  // A profile asked for from another page, shown once the feed is up.
  let pendingProfile = $state<string>();
  $effect(() => { if (community && pendingProfile) { community.profile(pendingProfile); pendingProfile = undefined; } });
  // The Rays shop on a tab asked for from another page, opened once Community is up.
  // A validator asked for from its owner's profile.
  let pendingValidator = $state<string>();
  $effect(() => { if (staking && pendingValidator) { staking.show(pendingValidator); pendingValidator = undefined; } });
  let pendingShop = $state<string>();
  $effect(() => { if (community && pendingShop) { community.shop(pendingShop); pendingShop = undefined; } });
  // What the pages showed last, for the open wallet and the signed-in account only.
  const last = new LastShown(() => ({ wallet: snapshot.overview.address, account: identity === null ? null : viewer }));
  $effect(() => { last.check(); });
  const feedMemory = new FeedMemory(last);
  let sharedPost = $state<number>();
  let mining = $state<Mining>();
  let miningVisit = $state(0);
  const miner = untrack(() => controls?.miner ? new MiningSession(controls.miner) : undefined);
  onMount(() => miner?.watch(() => page === 'Mining', () => settings.hidden));
  // Saved people follow their profiles: a new name, or a wallet they link later.
  $effect(() => {
    const owner = snapshot.overview.address;
    if (!settings.hidden && Object.keys(snapshot.contacts ?? {}).length) {
      untrack(() => void refreshPeople(controls?.payments, owner, refreshWallet, 1_800_000));
    }
  });
  let messages = $state<Messages>();
  const mailbox = new Mailbox(last);
  onDestroy(() => mailbox.stop());
  function openMessages(target: MessageTarget) {
    if (sending) return;
    mailbox.notice = undefined;
    if (messages) void messages.navigate(target);
    else { mailbox.target = target; open('Messages'); }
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
    if (page !== 'Messages' && controls?.messages) return mailbox.watch(controls.messages);
  });
  let explorer = $state<Explorer>();
  let recipient = $state('');
  let sending = $state(false);
  let savedScroll = 0;

  let settingsPanel = $state<Settings>();
  let settingsSection = $state<string>();
  export function showProfile(name: string) {
    if (!controls?.community) return;
    if (community) { if (page !== 'Community') open('Community'); community.profile(name); }
    else { pendingProfile = name; open('Community'); }
  }
  /** The Rays shop, on a tab such as 'Send effects'. */
  export function showShop(tab: string) {
    if (!controls?.community) return;
    if (community) { if (page !== 'Community') open('Community'); community.shop(tab); }
    else { pendingShop = tab; open('Community'); }
  }
  export function manageWallets() {
    // Linking a wallet is the website's own page: it proves the wallet is yours without holding it.
    if (portal) { if (viewer) window.open('/account/', '_blank', 'noopener'); else editProfile(); return; }
    settingsSection = 'wallets'; open('Settings');
  }
  provideWalletSettings(manageWallets);
  export function editProfile() {
    if (signIn && !viewer) { signIn(); return; }
    settingsSection = 'profile'; open('Settings');
  }
  let networkPanel = $state<Portfolio>();
  let start = $state<TransferTarget>();
  let launchId = $state(0);
  const transfer = $derived(networkPanel?.inspector());
  // Drafts survive navigation but not a restart, including attachments
  // and replies in conversations that are no longer on screen.
  export function updateBlocked() {
    return sending || shown === 'Send' || swapping || !!exchangeSession?.paying || mailbox.funding || uploads.busy()
      || Object.values(mailbox.drafts).some(d => d.sending || d.body.trim() || d.photos?.length || d.gif || d.edit || d.reply)
      || Object.values(feedMemory.drafts).some(d => d.sending || d.body.trim() || d.photos.length || d.gif || d.poll || d.quote);
  }

  export function refreshPage() {
    if (networkPanel && !page) { void networkPanel.refresh(); return true; }
    if (settingsPanel) { settingsPanel.refresh(); return true; }
    const active = apps ?? community ?? messages ?? world ?? explorer ?? mining ?? staking ?? exchange;
    if (!active) return false;
    void active.refresh();
    // Mining also needs a fresh wallet snapshot for rewards and connectivity.
    return active !== mining;
  }

  async function leavePage() {
    page = home;
    drawer = false;
    await tick();
    if (main) main.scrollTop = savedScroll;
  }
  let party = $state<string>();
  let period = $state<Period>('All time');
  let tokenFilter = $state<Filter>('All');
  let unit = $state<Unit>('ORN');
  const choices = $derived<Asset[]>([
    { unit: 'ORN', balance: snapshot.overview.balance, entries: snapshot.entries, loading: snapshot.loading },
    ...(snapshot.otherAssets ?? []),
  ]);
  const asset = $derived(choices.find(a => a.unit === unit) ?? choices[0]!);
  let chain = $state<number>();
  let portfolio = $state(false);
  $effect(() => { if (settings.hidden) { portfolio = false; chain = undefined; } });
  let swapping = $state(false);
  const transfers = $derived(controls?.payments?.transfers);
  // Solana's panel (chain -1) is USDT's, so a swap from it pays USDT.
  const swapInput = $derived(chain === -1 ? 'USDT' : asset.unit);
  const canSwap = $derived(swapInput !== 'ORN' && !!transfers?.swap);
  const pickerSwap = $derived(phone && canSwap ? () => { swapping = true; } : undefined);
  // The Exchange opens the swap on its own coin and amount, whatever the wallet shows.
  let swapFrom = $state<{ initial: SwapUnit; amount?: string }>();
  const swapOpen = $derived(swapping && !!transfers?.swap && !settings.hidden && (!!swapFrom || swapInput !== 'ORN'));
  $effect(() => { if (!swapOpen) { swapping = false; swapFrom = undefined; } });
  // USDT isn't one of the wallet's assets: the portfolio client reads its balance.
  const readUsdt = $derived.by(() => {
    const client = controls?.portfolio, wallet = owner;
    return client && snapshot.solanaAddress && !settings.hidden
      ? () => client.request<string>(wallet, { kind: 'solana_usdt' }) : undefined;
  });
  function swapToSol(coin: SwapCoin, amount?: string) {
    swapFrom = { initial: coin, amount };
    swapping = true;
  }
  // After a swap into SOL: straight to the Exchange's Buy side.
  async function buyOrn() {
    swapping = false;
    open('Exchange');
    await tick();
    exchange?.buy();
  }
  // A shared app's card in a chat or Community: its page in Apps, which goes back there.
  async function viewApp(id: string, chat?: MessageTarget) {
    const from = page;
    open('Apps');
    await tick();
    apps?.show(id, () => {
      if (from === 'Messages' && chat) openMessages(chat);
      else if (from && from !== 'Apps') open(from);
      else void leavePage();
    });
  }
  // An offer's card in a chat or Community: the Exchange, with that offer filled in.
  async function tradeOffer(offer: BoardOffer) {
    open('Exchange');
    await tick();
    exchange?.take(offer);
  }
  const canSend = $derived(!!controls?.payments && !!snapshot.payment &&
    (asset.unit === 'ORN' || !!controls.payments.transfers));
  onDestroy(setupRobots());
  const owner = $derived(snapshot.overview.address);
  // SOL and USDC need this wallet's addresses verified on this device first.
  // One unlock covers Solana, Bitcoin and every EVM network.
  const addressesLocked = $derived(!snapshot.solanaAddress && !!transfers);
  async function unlockAddresses() {
    const wallet = owner;
    await transfers!.setup(wallet);
    if (owner === wallet) await refreshWallet();
  }
  let nexusPage = $state<Nexus>();
  const nexus = $derived(!phone && new NexusSession(controls?.community, viewer, owner));
  $effect(() => {
    const session = nexus;
    if (session) return untrack(() => session.watch(() => settings.hidden));
  });
  const stakingSession = $derived(controls?.staking && new StakingSession(controls.staking, () => snapshot.entries, owner));
  const exchangeSession = $derived(controls?.exchanges?.orien && owner ? new ExchangeSession(controls.exchanges.orien) : undefined);
  // The ORN in sell orders have left the balance: read again when it moves, and when a sale's SOL comes in.
  $effect(() => {
    void snapshot.overview.balance; void snapshot.otherAssets?.find(a => a.unit === 'SOL')?.balance;
    const session = exchangeSession;
    if (session) untrack(() => void session.readSellable());
  });
  // The worth of balances, and of staking earnings: read while a page shows them.
  $effect(() => {
    const session = !phone && (!page || page === 'Staking') && !settings.hidden && exchangeSession;
    if (session) return untrack(() => session.watchPrices());
  });
  const newOrders = new NewOrders();
  $effect(() => {
    const market = !phone && controls?.exchanges?.orien;
    if (market) return untrack(() => newOrders.watch(market));
  });
  $effect(() => { if (page === 'Exchange') return untrack(() => newOrders.visit()); });
  $effect(() => {
    if (page !== 'Exchange' || !exchangeSession) return;
    const listed = [...exchangeSession.offers.map(o => 'sell' + o.id), ...(exchangeSession.book?.offers ?? []).map(o => 'buy' + o.id)];
    untrack(() => newOrders.listed(listed));
  });
  const newPosts = new NewPosts();
  $effect(() => {
    const client = !phone && network, who = viewer ?? null;
    if (client) return untrack(() => newPosts.watch(client, who));
  });
  $effect(() => { if (page === 'Community') return untrack(() => newPosts.visit()); });
  const profiles = $derived(new ActivityProfiles(owner, controls));
  provideProfiles(() => profiles);
  const cursor = $derived(asset.next);
  const activeUnit = $derived(asset.unit);
  const older = $derived(new SolanaPages(owner, activeUnit, cursor));
  const rows = $derived(indexActivity(flagLookalikes(
    older.entries.length ? [...asset.entries, ...older.entries] : asset.entries, snapshot, asset.unit), snapshot.contacts));
  const filter = $derived(asset.unit === 'ORN' ? settings.filter : tokenFilter);
  const filtered = $derived.by(() => {
    if (settings.hidden) return [];
    const start = startOfPeriod(period);
    return rows.filter(row => row.time >= start && matches(row, filter)
      && (!party || row.counterparty === party));
  });

  function setFilter(next: Filter) {
    if (asset.unit === 'ORN') settings.filter = next;
    else tokenFilter = next;
  }

  function clearFilters() {
    setFilter('All');
    period = 'All time';
    party = undefined;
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
  const selected = $derived.by(() => {
    const entry = filtered.find(row => row.key === key);
    return entry && profiles.identify(entry);
  });
  const shown = $derived(transfer?.panel ?? (panel === 'Payment details' && !selected ? null : panel));

  let toggle = $state<HTMLButtonElement>();
  let inspector = $state<HTMLDivElement>();

  // iPhone: Contacts opened from More goes back to More, and keeps More lit.
  let paneFromMore = $state(false);
  $effect(() => { if (panel !== 'Contacts') paneFromMore = false; });

  function closeInspector() {
    if (!shown || sending) return;
    transfer?.close();
    const toMore = paneFromMore;
    panel = null;
    if (toMore) { page = 'More'; return; }
    if (inspector?.contains(document.activeElement)) {
      toggle?.focus({ preventScroll: true });
    }
  }

  function switchChain(id: number, target?: TransferTarget) {
    if (sending) return;
    reset();
    if (target) launchId++;
    start = target;
    chain = id;
  }
  function changeUnit(next: Unit) {
    if (sending) return;
    const restorePanel = shown;
    reset(next);
    if (restorePanel === 'Receive' || restorePanel === 'Contacts') open(restorePanel);
  }

  function reset(next: Unit = 'ORN') {
    if (sending) return;
    start = undefined;
    chain = undefined;
    recipient = '';
    unit = next;
    onCurrency?.(next);
    drawer = false;
    key = undefined;
    panel = null;
    period = 'All time';
    tokenFilter = 'All';
    party = undefined;
    if (main) main.scrollTop = 0;
  }

  // The Explorer is a website of its own, so the Portal goes there.
  const EXPLORER = 'https://explorer.orien.network/';
  function showAddress(address: string) {
    if (portal) { window.open(EXPLORER + 'address/' + address + '/', '_blank', 'noopener'); return; }
    open('Explorer');
    void tick().then(() => explorer?.open({ kind: 'address', address }));
  }
  function open(next: Destination) {
    if (portal && next === 'Explorer') { window.open(EXPLORER, '_blank', 'noopener'); return; }
    if (sending || (portal && !rooms.includes(next))) return;
    if (next === 'Send') {
      if (canSend) sendTo('');
      return;
    }
    drawer = false;
    // Without the built-in exchange, the independent ones are what there is to open.
    if (next === 'Exchange' && !exchangeSession) {
      showExchanges = !!controls?.exchanges;
      return;
    }
    if (next === 'Orienverse' && !controls?.messages?.world) return;
    if (phone && next === 'Nexus') return;
    if (next === 'Crew' && !controls?.community) return;
    if (next === 'Nexus' || next === 'WalletConnect' || next === 'Apps' || next === 'Explorer' || next === 'Messages' || next === 'Mining' || next === 'Community' || next === 'Crew' || next === 'Orienverse' || next === 'Collectables' || next === 'OrienTube' || next === 'Settings' || next === 'More' || (next === 'Exchange' && !!exchangeSession) || (next === 'Staking' && controls?.staking)) {
      if (next === page) {
        if (next === 'Nexus') nexusPage?.home();
        else if (next === 'Mining') ++miningVisit;
        else if (next === 'Apps') apps?.home();
        else if (next === 'Explorer') explorer?.home();
        else if (next === 'Messages') messages?.home();
        else if (next === 'Community') community?.home();
        else if (next === 'Crew') crewPage?.home();
        else if (next === 'Orienverse') world?.home();
        else if (next === 'Collectables') collectables?.home();
        return;
      }
      sharedPost = undefined;
      if (!page) savedScroll = main?.scrollTop ?? 0;
      // Contacts opened from More belongs to More: leaving it closes it.
      if (paneFromMore) panel = null;
      page = next;
      return;
    }
    const fromMorePage = phone && page === 'More';
    if (page) void leavePage();
    if (next === 'Payment details') {
      const row = selected ?? filtered.find(row => !row.imitates);
      if (row) select(row);
      return;
    }
    if (next === 'Staking' || next === 'Your wallet') {
      if (asset.unit !== 'ORN') reset();
    }
    if (next === 'Exchange') return;
    transfer?.close();
    panel = next;
    paneFromMore = fromMorePage && next === 'Contacts';
  }

  function showValidator(account: string) { pendingValidator = account; open('Staking'); }

  function sendTo(address: string) {
    if (sending || !controls?.payments || !snapshot.payment) return;
    drawer = false;
    if (page === 'Explorer' && unit !== 'ORN') reset();
    if (page) void leavePage();
    if (address) profiles.lookupPeople([address]);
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
    if (!filtered.some(entry => entry.key === row.key)) clearFilters();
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

  // Which tab of the iPhone's bar is lit: the pages reached from More keep
  // More lit, and Back on them returns there.
  const fromMore = ['Mining', 'Staking', 'Settings', 'Apps', 'Orienverse', 'Collectables', 'OrienTube', 'More'] as const;
  const tab = $derived<Tab>(!page ? (paneFromMore && shown ? 'More' : 'Wallet') : (fromMore as readonly string[]).includes(page) ? 'More' : page as Tab);
  let switching = $state(false);
  let switcher = $state<HTMLButtonElement>();
  const account = $derived(snapshot.wallets?.find(w => w.address === snapshot.overview.address));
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
  // iPhone: the visible Back button of the page that's open, if any.
  function backButton() {
    return [...(shell?.querySelectorAll<HTMLButtonElement>('button') ?? [])]
      .find(button => button.getAttribute('aria-label') === t('Back') && !button.disabled && button.offsetParent);
  }

  // As in iPhone apps, tapping the open tab goes back a level, or else
  // scrolls its list to the top.
  function backOrTop() {
    const back = backButton();
    if (back) { back.click(); return; }
    for (const list of shell?.querySelectorAll<HTMLElement>('*') ?? []) {
      if (list.scrollTop > 0 && list.offsetParent) list.scrollTo({ top: 0, behavior: 'smooth' });
    }
  }

  // and a swipe in from the left edge goes back.
  let edge: { x: number; y: number } | undefined;
  function edgeStart(event: TouchEvent) {
    const touch = event.touches[0];
    edge = touch && event.touches.length === 1 && touch.clientX < 24 ? { x: touch.clientX, y: touch.clientY } : undefined;
  }
  function edgeEnd(event: TouchEvent) {
    const touch = event.changedTouches[0];
    const from = edge;
    edge = undefined;
    if (!from || !touch || touch.clientX - from.x < 60 || Math.abs(touch.clientY - from.y) > 50) return;
    const back = backButton();
    if (back) { haptic(); back.click(); }
  }

  $effect(() => {
    if (!phone || !shell) return;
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
    if (phone && next === tab && next !== 'Wallet' && next !== 'More') { backOrTop(); return; }
    if (next === 'Wallet') {
      if (page) void leavePage();
      else if (shown) reset(unit);
      else main?.scrollTo({ top: 0, behavior: 'smooth' });
      return;
    }
    if (next === 'More' && page && page !== 'More' && tab === 'More') { page = 'More'; return; }
    open(next);
  }

  function keyboard(event: KeyboardEvent) {
    if (pieceIndex !== undefined || sending || portfolio || swapping || showExchanges || document.querySelector("dialog.wc-sheet[open]")) return;
    if (event.defaultPrevented || event.isComposing || event.target instanceof HTMLSelectElement) return;
    if (page) {
      if (overlay && event.key === 'Escape') drawer = false;
      else if (page === 'Nexus' && event.key === 'Escape') nexusPage?.home();
      else if (page === 'WalletConnect' && event.key === 'Escape') void leavePage();
      else if (!overlay) (apps ?? community ?? messages ?? world ?? (page === 'OrienTube' ? tube : undefined) ?? explorer ?? mining ?? staking ?? exchange)?.keyboard(event);
      return;
    }
    if (event.key === 'Escape') {
      if (compact && drawer) drawer = false;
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
{#if controls?.portfolio && !settings.hidden}
  {#key owner}
    {@const selected = owner}
    <WalletConnect bind:this={wc} mobile={phone} walletName={snapshot.walletName} wallets={connectWallets} switchWallet={canSwitch && !sending ? connectAs : undefined} navigate={() => open('WalletConnect')} current={() => !settings.hidden && owner === selected}
      request={data => controls!.portfolio!.request(selected, data)}/>
  {/key}
{/if}
{#if portfolio && controls?.portfolio && !settings.hidden}
  {#key owner}
    <Portfolio {snapshot} market={exchangeSession} inOrders={exchangeSession?.inOrders} client={controls.portfolio} close={() => portfolio = false}
      launch={target => { portfolio = false; switchChain(target.chain, target); }}
      select={(next, action) => {
        portfolio = false;
        reset(next);
        if (action) open(action);
      }}/>
  {/key}
{/if}
{#if swapOpen && transfers?.swap}
  {#key owner}
    <SolanaSwap {owner} initial={swapFrom?.initial ?? (swapInput as SwapUnit)} amount={swapFrom?.amount} {choices} client={transfers.swap}
      usdt={readUsdt} setup={addressesLocked ? unlockAddresses : undefined}
      openLink={controls?.community ? url => controls!.community!.request(null, { kind: 'open', url }) : undefined}
      buy={exchangeSession ? buyOrn : undefined} {refreshWallet} close={() => swapping = false}/>
  {/key}
{/if}
{#if exchangeSession || controls?.staking}<TradeAlert open={() => open('Exchange')} stake={() => open('Staking')}/>{/if}
{#if showExchanges && controls?.exchanges}
  <Exchanges client={controls.exchanges} close={() => showExchanges = false}/>
{/if}
<div class="workspace" bind:this={shell} inert={showExchanges || swapping || portfolio} class:phone class:sending={phone && sending} class:wide={!compact && !settings.collapsed} class:details={!page && !!shown && split} class:pane={phone && !page && !!shown} class:slim>
  {#if mailbox.notice && !sending}
    {@const notice = mailbox.notice}
    <button class="action message-alert" onclick={() => openMessages(notice)}><Bell size={14}/>{t('New message')}</button>
  {/if}
  {#if !phone && (split || drawer)}
    {#if overlay}<button class="backdrop" aria-label={t('Close')} onclick={() => drawer = false}></button>{/if}
    <div class="rail" class:overlay inert={sending}>
      <Sidebar connect={wc ? () => { drawer = false; wc?.manage(); } : undefined} messagesUnread={mailbox.unread} ordersNew={!!exchangeSession && newOrders.has(viewer)} postsNew={newPosts.any} {snapshot} {slim} {controls} {miner} panel={page ?? shown} {open} reset={() => page ? leavePage() : reset()}
        close={() => { if (compact) drawer = false; else settings.collapsed = true; }}/>
    </div>
  {/if}

  {#snippet menu()}
    {#if phone}
      {#if page && page !== 'More' && tab === 'More'}
        <button class="icon back" aria-label={t('Back')} title={t('Back')} onclick={() => { if (page === 'Orienverse') world?.back(); else if (page !== 'OrienTube' || !tube?.back()) page = 'More'; }}><ChevronLeft size={20}/></button>
      {/if}
    {:else if slim || !split}
      <button class="icon" disabled={sending} aria-label={t('Open') + ' · ' + (portal ? 'Portal' : t('Wallet'))} aria-expanded="false"
        title={t('Open') + ' · ' + (portal ? 'Portal' : t('Wallet'))} onclick={() => { if (compact) drawer = true; else settings.collapsed = false; }}><PanelLeft size={17}/></button>
    {/if}
  {/snippet}

  <!-- The bell sits on every page's top bar, just left of the profile menu. -->
  {#snippet notices()}
    {#if controls?.community && viewer}
      {#key viewer}
        <Notices client={network!} {viewer} picture={profiles.picture} disabled={sending}
          message={openMessages} profile={showProfile}
          trade={exchangeSession ? () => open('Exchange') : undefined}
          stake={controls.staking ? showValidator : undefined}
          video={id => watchVideo(id)} post={id => {
            if (page === 'Community' && community) community.post(id);
            else { open('Community'); sharedPost = id; }
          }}/>
      {/key}
    {/if}
  {/snippet}
  {#snippet pageBanner(busy?: boolean, wide?: boolean)}
    {@render banner?.(busy, wide, notices)}
  {/snippet}

  {#if page === 'More'}
    <div class="page">
      <PhoneMore {snapshot} {controls} {miner} {open} banner={phone || !banner ? banner : pageBanner}/>
    </div>
  {:else if page === 'Mining'}
    <div class="page" inert={overlay}>
      {#key miningVisit}
        <Mining bind:this={mining} {menu} banner={phone || !banner ? banner : pageBanner} {snapshot} {miner} read={controls?.explore}
          exit={leavePage} {editProfile} rewards={showMiningRewards}
          crew={controls?.community && network && viewer ? { load: () => network!.request(viewer!, { kind: 'crew' }), open: () => open('Crew') } : undefined}/>
      {/key}
    </div>
  {:else if page && page !== 'OrienTube'}
    <div class="page" inert={overlay}>
      {#if (page === 'Nexus' || page === 'Crew') && (identity === null || (portal && !viewer))}
        <MembersPage title={t(page)} icon={page === 'Nexus' ? Dashboard : Flag} signIn={editProfile} {menu} banner={phone || !banner ? banner : pageBanner}
          why={page === 'Nexus' ? t('Sign in to Orien Network to open your Nexus board.') : t('Sign in to Orien Network to start or join a crew.')}/>
      {:else if page === 'Nexus' && nexus}
        {#key nexus}
          <Nexus bind:this={nexusPage} session={nexus} {menu} banner={phone || !banner ? banner : pageBanner} {snapshot} {miner} {controls} {open} exchange={exchangeSession}
            manageRigs={async () => { open('Mining'); await tick(); mining?.showRigs(); }}/>
        {/key}
      {:else if page === 'WalletConnect'}
        {#if wc}
          {@const content = wc.page()}
          {@render content(menu, phone || !banner ? banner : pageBanner)}
        {:else}
          <button class="action" onclick={leavePage}>{t('Back')}</button>
        {/if}
      {:else if page === 'Settings'}
        <Settings bind:this={settingsPanel} accountId={viewer} {identity} {menu} banner={phone || !banner ? banner : pageBanner} service={controls?.settings} community={network}
          {snapshot} {controls} {refreshWallet} bind:section={settingsSection} onProfileSaved={profileSaved}/>
      {:else if page === 'Apps' && controls?.apps}
        <Apps bind:this={apps} {menu} banner={phone || !banner ? banner : pageBanner} client={controls.apps} exit={leavePage}/>
      {:else if page === 'Staking' && controls && stakingSession}
        {#key stakingSession}
          <Staking bind:this={staking} {menu} banner={phone || !banner ? banner : pageBanner} session={stakingSession} {snapshot} picture={controls.community?.picture ?? controls.messages?.picture}
            exit={leavePage} {refreshWallet} account={identity === null ? null : viewer} message={controls.messages ? openMessages : undefined}
            profile={controls.community ? name => { pendingProfile = name; open('Community'); } : undefined}
            explore={showAddress} read={controls.explore} manager={controls.manager} market={exchangeSession}
            choose={(wallet, validator) => { unstakeFrom(wallet, validator); controls.choose(wallet); }} bind:unstaking
            openLink={controls.community ? url => controls.community!.request(null, { kind: 'open', url }) : undefined}/>
        {/key}
      {:else if page === 'Exchange' && exchangeSession}
        {#key exchangeSession}
          <Exchange bind:this={exchange} {menu} banner={phone || !banner ? banner : pageBanner} session={exchangeSession} fresh={newOrders.marked(viewer)} others={controls?.exchanges} {snapshot} exit={leavePage} {refreshWallet}
            usdt={readUsdt} swap={transfers?.swap && !settings.hidden ? swapToSol : undefined}/>
        {/key}
      {:else if page === 'Orienverse' && controls?.messages?.world}
        {#key viewer}
          <Orienverse bind:this={world} {menu} banner={phone || !banner ? banner : pageBanner} {viewer} {chat} community={network} read={controls.messages.world} picture={profiles.picture} exit={() => { if (phone) page = 'More'; else void leavePage(); }}
            signIn={editProfile} adopt={() => openMessages({ pet: true })}/>
        {/key}
      {:else if page === 'Collectables'}
        <Collectables bind:this={collectables} {menu} client={network} {viewer} tip={() => tipWallet(controls, snapshot)} banner={phone || !banner ? banner : pageBanner} exit={() => { if (phone) page = 'More'; else void leavePage(); }}/>
      {:else if page === 'Crew' && controls?.community}
        {#key viewer}
          <Crew bind:this={crewPage} {menu} banner={phone || !banner ? banner : pageBanner} client={network!} {viewer} signIn={editProfile} {last}/>
        {/key}
      {:else if page === 'Community' && controls?.community}
        <Community bind:this={community} {menu} banner={phone || !banner ? banner : pageBanner} client={network!} memory={feedMemory}
          initialPost={sharedPost} exit={leavePage} {editProfile} tip={() => tipWallet(controls, snapshot)} message={openMessages}
          validator={controls?.staking ? showValidator : undefined} crews={() => { open('Crew'); void tick().then(() => crewPage?.leaderboard()); }}
          explore={showAddress}/>
      {:else if page === 'Messages'}
        <Messages bind:this={messages} {mailbox} community={network} feedMemory={feedMemory} viewProfile={showProfile} openShop={showShop} tip={() => tipWallet(controls, snapshot)} owner={snapshot.overview.address} names={Object.fromEntries((snapshot.wallets ?? []).map(w => [w.address, w.name]))} {menu} banner={phone || !banner ? banner : pageBanner} client={chat} exit={leavePage}
          openPost={controls?.community ? id => { open('Community'); sharedPost = id; } : undefined}/>
      {:else}
        <Explorer bind:this={explorer} {menu} banner={phone || !banner ? banner : pageBanner} read={controls?.explore} validators={controls?.staking?.validators} picture={profiles.picture}
          contacts={settings.hidden ? undefined : snapshot.contacts} exit={leavePage} {last}
          sendTo={!settings.hidden && controls?.payments && snapshot.payment ? sendTo : undefined}/>
      {/if}
    </div>
  {:else if !page}
  <header data-tauri-drag-region inert={overlay}>
    {#if phone}
      <button bind:this={switcher} class="switcher" disabled={sending} aria-haspopup={canSwitch ? 'dialog' : undefined}
        aria-expanded={canSwitch ? switching : undefined} onclick={() => { if (canSwitch) switching = !switching; else open('Your wallet'); }}>
        {#if !settings.hidden && account?.icon}<span aria-hidden="true">{account.icon}</span>{:else}<Mark size={19}/>{/if}
        <strong>{!settings.hidden && snapshot.walletName || t('Your wallet')}</strong>
        {#if canSwitch}<Chevrons size={14}/>{/if}
      </button>
      {#if switching && controls && canSwitch && switcher}
        <WalletMenu {snapshot} {controls} trigger={switcher} slim={false} close={() => switching = false}/>
      {/if}
    {/if}
    {@render menu()}
    <CurrencyTabs {choices} active={asset.unit} {panelId} change={changeUnit} {chain}
      switchChain={controls?.portfolio && !settings.hidden ? switchChain : undefined}/>
    {#if controls?.portfolio && !settings.hidden}
      <button class="portfolio" title={t('Portfolio')} aria-label={t('Portfolio')} aria-haspopup="dialog"
        disabled={sending} onclick={() => portfolio = true}><Layers size={18}/></button>
    {/if}
    <div class="spacer" data-tauri-drag-region></div>
    {#snippet beside()}
      <!-- Contacts is a side panel of the wallet, so it opens from here, not the sidebar.
           Contacts and the bell sit just left of the profile menu. -->
      <button class="icon contacts" disabled={sending} title={t('Contacts')} aria-label={t('Contacts')}
        aria-pressed={shown === 'Contacts'} onclick={() => shown === 'Contacts' ? closeInspector() : open('Contacts')}><BookUser size={16}/></button>
      {@render notices()}
    {/snippet}
    {#if phone}
      {@render banner?.()}
      <button class="icon explorer" disabled={sending} title={t('Explorer')} aria-label={t('Explorer')}
        onclick={() => open('Explorer')}><Telescope size={17}/></button>
      {@render notices()}
    {:else if banner}
      {@render banner(undefined, undefined, beside)}
    {:else}
      {@render beside()}
    {/if}
  </header>

  <div role="tabpanel" id={panelId} aria-labelledby={panelId + '-' + (chain === -1 ? 'SOL' : chain ?? networkOf(asset.unit))} inert={overlay}>
    <main bind:this={main} class:hidden={!split && !!shown} inert={sending}>
      {#if chain !== undefined && controls?.portfolio && !settings.hidden}
        {#key owner + '/' + chain + '/' + launchId}
          <Portfolio bind:this={networkPanel} inspect bind:sending bind:start {snapshot} market={exchangeSession} swap={chain === -1 && canSwap ? () => swapping = true : pickerSwap} client={controls.portfolio} tab={chain} privacy={togglePrivacy}
            close={() => chain = undefined} select={(next, action) => {
              changeUnit(next);
              if (action) open(action);
            }}/>
        {/key}
      {:else}
      <BalanceCard {asset} swap={!phone && canSwap ? () => swapping = true : undefined} staked={snapshot.overview.staked} inOrders={exchangeSession?.inOrders} {open} {togglePrivacy} {canSend}
        pending={asset.unit === 'ORN' && canSend && !!snapshot.payment?.pending}>
        {#snippet worth()}{#if exchangeSession}<Worth market={exchangeSession} unit={asset.unit} balance={asset.balance}/>{/if}{/snippet}
      </BalanceCard>
      {#if networkOf(asset.unit) === 'SOL'}
        <SolanaAssets {choices} swap={pickerSwap} active={asset.unit} change={changeUnit} client={controls?.portfolio}
          owner={snapshot.overview.address} address={snapshot.solanaAddress}
          usdt={controls?.portfolio && !settings.hidden ? () => switchChain(-1) : undefined}/>
      {/if}
      {#if !settings.hidden && networkOf(asset.unit) === 'SOL' && addressesLocked}
        <UnlockAddresses unlock={unlockAddresses}/>
      {:else if !settings.hidden && asset.notice}
        <p class="notice" role="status">{asset.notice}</p>
      {/if}
      {#key asset.unit}
        {#snippet olderActivity()}<SolanaMore pages={older} client={controls?.portfolio}/>{/snippet}
        <Activity footer={olderActivity} emptyText={older.next && !asset.notice ? 'No payments in this range' : undefined} {profiles} unit={asset.unit} entries={filtered} loading={asset.loading} unavailable={!!asset.notice || !!asset.incomplete} {select} bind:period {filter} {setFilter} {clearFilters}
          {party} partyName={party ? snapshot.contacts?.[party] : undefined} clearParty={() => party = undefined}
          selected={shown === 'Payment details' ? selected?.key : undefined}/>
      {/key}
      {/if}
    </main>
    {#if shown}
      <div class="inspector" bind:this={inspector}>
        {#key shown}
          <Inspector {transfer} {profiles} panel={shown} {snapshot} unit={asset.unit} {rows} {selected} {select} {showParty} close={closeInspector}
            payments={controls?.payments} {recipient} sendTo={canSend ? sendTo : undefined} {showReceipt} {refreshWallet} bind:sending/>
        {/key}
      </div>
    {/if}
  </div>
  {/if}
  <!-- Stays while its video plays, so the video carries on in a corner of every other page. -->
  {#if page === 'OrienTube' || tube?.watching()}
    <div class="page tube-page" class:away={page !== 'OrienTube'} class:under={overlay} inert={overlay}>
      {#key viewer}
        <OrienTube bind:this={tube} start={tubeStart?.id} leave={leaveTube} away={page !== 'OrienTube'} reopen={() => open('OrienTube')} picture={profiles.picture}
          community={network} memory={feedMemory} tip={() => tipWallet(controls, snapshot)} message={openMessages} profile={showProfile} {menu} {viewer} signIn={editProfile} banner={phone || !banner ? banner : pageBanner}/>
      {/key}
    </div>
  {/if}
  {#if phone && !sending}
    <PhoneTabs connect={wc ? () => wc?.manage() : undefined} current={tab} unread={mailbox.unread} choose={chooseTab}/>
  {/if}
  {#if shared && shared.viewer === viewer && pieceIndex !== undefined}
    {#key shared}
      <PieceViewer list={[shared.piece]} bind:index={pieceIndex} client={network} {viewer} tip={() => tipWallet(controls, snapshot)} buy={shared.buy}/>
    {/key}
  {/if}
  <EmojiZoom/>
</div>

<style>
  header :is(.explorer, .contacts) { flex: none; }
  .portfolio { flex: none; display: inline-flex; align-items: center; justify-content: center; gap: 6px; min-height: 36px;
    padding: 0 9px; border-radius: 10px; color: var(--ink); font-size: 13px; font-weight: 540; }
  .portfolio:hover { background: var(--stroke); }

  .workspace {
    --left: 0px; --right: 0px;
    height: 100%; display: grid; position: relative;
    grid-template: 50px minmax(0, 1fr) / var(--left) minmax(0, 1fr) var(--right);
  }
  .message-alert { position: absolute; right: 18px; top: 55px; z-index: 6; background: var(--panel); box-shadow: 0 8px 30px #0004; }
  .wide { --left: 224px; }
  .page { grid-area: 1 / 2 / -1 / -1; min-width: 0; min-height: 0; }
  /* Over everything drawn on a page (up to 5), under dialogs (6 and up) and the open sidebar. Hidden but for the small player, so clicks pass through. */
  .tube-page.away { position: relative; z-index: 5; visibility: hidden; }
  .tube-page.away.under { z-index: 1; }
  .slim .page { grid-column-start: 1; --inset: var(--left); }
  :global(.desktop:not(.frameless)) .workspace:not(.wide) .page { --traffic: 96px; }
  .slim { --left: 60px; }
  .slim .rail { grid-row-start: 2; }
  .slim header { grid-column-start: 1; padding-left: var(--left); --tab-leading-inset: 0px; }
  .slim header > .icon:not(.explorer, .contacts) {
    position: absolute; left: calc(var(--left) / 2); transform: translateX(-50%);
  }
  .details { --right: 344px; }
  .rail { grid-area: 1 / 1 / -1 / 2; min-height: 0; }
  .rail.overlay { position: absolute; width: min(250px, 90vw); height: 100%; z-index: 3; }
  .backdrop { position: absolute; inset: 0; background: #0006; z-index: 2; }
  [role="tabpanel"] {
    grid-area: 2 / 2 / 3 / -1; display: grid;
    grid-template: minmax(0, 1fr) / minmax(0, 1fr) var(--right);
  }
  /* Content keeps the gutter; dividing lines inside reach both edges (see --gutter users). */
  main { grid-area: 1 / 1; overflow-y: auto; --gutter: 34px; padding: 0 var(--gutter) 36px; }
  .hidden { display: none; }
  .notice { margin-top: 16px; color: var(--dim); font-size: 13px; }
  .inspector { grid-area: 1 / 1; min-height: 0; }
  .details .inspector { grid-area: 1 / 2; }
  header { min-width: 0; display: flex; align-items: center; gap: 8px; grid-area: 1 / 2 / 2 / -1; border-bottom: 1px solid var(--stroke); padding: 0 20px 0 26px; color: var(--dim); font-size: 13px; }
  /* Keep the toggle in the flow after the native Mac window controls. */
  :global(.desktop:not(.frameless)) .workspace:not(.wide) header { padding-left: 96px; --tab-leading-inset: 3px; }
  :global(.desktop:not(.frameless)) .slim header > .icon { position: static; transform: none; }
  .spacer { flex: 1; align-self: stretch; }
  @media (max-width: 1190px) {
    main { --gutter: 23px; }
    header { padding-inline: 13px; gap: 4px; }
    .details { --right: 310px; }
  }
  @media (max-width: 740px) {
    header { padding-inline: 6px; gap: 1px; }
    main { --gutter: 18px; }
  }
  @media (max-width: 660px) {
    .workspace { grid-template-rows: 90px minmax(0, 1fr); }
    header { flex-wrap: wrap; row-gap: 0; }
    .spacer { flex: none; margin-left: auto; }
  }
  /* iPhone: room for the tab bar (it covers the home indicator's strip too);
     none while typing, when the keyboard takes its place. */
  .phone { --tabbar: 49px; padding-bottom: calc(var(--tabbar) + 1px + env(safe-area-inset-bottom)); }
  .phone.sending, :global(.kb-up) .phone { padding-bottom: 0; }
  /* On the iPhone a pane (Send, Receive, a payment, Contacts) opens as its own
     screen over the wallet, with its own bar, so it needs no edge of its own. */
  .phone .inspector :global(aside) { border-left: none; --gutter: 16px; background: none; }
  .pane > header { display: none; }
  .pane [role="tabpanel"] { grid-row: 1 / -1; }
  .phone header { padding: 0 8px 0 12px; }
  .phone main { --gutter: 16px; }
  .phone .page { --traffic: 12px; }
  .switcher { display: flex; align-items: center; gap: 8px; min-height: 40px; max-width: 58%; padding: 0 6px; color: var(--ink); -webkit-tap-highlight-color: transparent; }
  .switcher span { font-size: 19px; }
  .switcher strong { font-size: 15.5px; font-weight: 560; letter-spacing: -.02em; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .switcher :global(svg:last-child) { color: var(--dim); }
  .back { margin-left: -6px; color: var(--ink); }
</style>
