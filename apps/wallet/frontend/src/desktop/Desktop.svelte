<script lang="ts">
  import ImageDownloads from '../components/ImageDownloads.svelte';
  import { onMount, setContext, type Snippet } from 'svelte';
  import { watchUpdates } from './idleUpdates.ts';
  import WindowControls, { type DesktopWindow } from './WindowControls.svelte';
  import PasswordPrompt, { type Prompt, type PromptHost } from './PasswordPrompt.svelte';
  import AiAsk from './AiAsk.svelte';
  import AiProgress from './AiProgress.svelte';
  import AppPay from './AppPay.svelte';
  import { provideAi, type AskHost } from '../services/ai.ts';
  import type { PayAskHost } from '../services/appPay.ts';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import ScanFace from '@lucide/svelte/icons/scan-face';
  import Mark from '../components/Mark.svelte';
  import Loading from '../components/Loading.svelte';
  import Modal from '../components/Modal.svelte';
  import AddWallet from '../features/settings/AddWallet.svelte';
  import type { WalletManager, Invitation } from '../services/management.ts';
  import Workspace from '../features/home/Workspace.svelte';
  import AccountMenu from '../features/account/AccountMenu.svelte';
  import Passport from '../features/passport/Passport.svelte';
  import StampAlerts from '../features/passport/StampAlerts.svelte';
  import { StampActivity } from '../features/passport/activity.svelte.ts';
  import StampInbox from '../features/passport/StampInbox.svelte';
  import { providePassport } from '../features/passport/context.ts';
  import { Account } from '../features/account/account.svelte.ts';
  import { Display, setDisplay, type Preferences } from '../preferences.svelte.ts';
  import { engineTranslations } from '../features/exchange/engine.ts';
  import { ordersPath } from '../services/newOrders.ts';
  import type { Sellable } from '../services/exchange.ts';
  import type { MessageQuery } from '../services/messages.ts';
  import type { Order } from '../services/staking.ts';
  import type { TransferReceipt } from '../services/payments.ts';
  import { followTransfer, newerBalances, type SolanaBalance } from '../services/solanaReads.ts';
  import type { Asset, Snapshot, Unit, WalletControls } from '../services/wallet.ts';
  import '../styles/base.css';
  import { phone } from '../platform.ts';

  type Profile = Snapshot & {
    hidden: boolean; language?: string; historyLocal: boolean;
  };
  type Solana<Part> = { owner: string; address: string; assets: Part[] };
  type SolanaBalances = Solana<SolanaBalance>;
  type SolanaPayments = Solana<Pick<Asset, 'unit' | 'entries' | 'incomplete' | 'next'>>;
  type Bridge = {
    core: { Channel: new (handler: (step: Invitation) => void) => unknown; invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> };
    window?: { getCurrentWindow(): DesktopWindow };
    event?: { listen<T>(name: string, handler: (event: { payload: T }) => void): Promise<() => void> };
  };
  const bridge = (window as Window & { __TAURI__?: Bridge }).__TAURI__;
  const mainWindow = phone ? undefined : bridge?.window?.getCurrentWindow();
  // iPhone: the keyboard is up (the page then ends at its top edge), and a
  // cover while the app is away when Face ID guards opening it.
  let keyboardUp = $state(false);
  let veiled = $state(false);
  let lockOnOpen = false;
  let frameless = $state(false);
  // Native code asks for wallet passwords and recovery words through this.
  const prompts: PromptHost | undefined = bridge && {
    async next(after) {
      const prompt = await bridge.core.invoke<Prompt | null>('password_prompt', { after });
      if (prompt) typing = [...typing, prompt.id];
      return prompt;
    },
    async waiting() {
      const open = await bridge.core.invoke<number[]>('password_waiting');
      typing = typing.filter((id, i) => !i || open.includes(id));
      return open;
    },
    saveBackup: id => bridge.core.invoke('save_backup', { id }),
    async answer(id, reply) {
      // The next step of the same thing (confirm it, write it down) opens within this time.
      setTimeout(() => { typing = typing.filter(open => open !== id); }, 700);
      await bridge.core.invoke('password_answer', { id, reply });
    },
  };
  // The password prompts on screen. An AI's question waits for them: it would take the keys being typed.
  let typing = $state.raw<number[]>([]);
  // An AI app waits for a yes or no here (Settings, Connect your AI).
  const asks: AskHost | undefined = phone ? undefined : bridge && {
    next: after => bridge.core.invoke('ai_ask', { after }),
    open: () => bridge.core.invoke('ai_open'),
    answer: (id, allow, skip, words) => bridge.core.invoke('ai_answer', { id, allow, skip: skip ?? [], words: words ?? {} }),
    progress: () => bridge.core.invoke('ai_progress'),
  };
  // An app asks to be paid in Rays or ORN.
  const payAsks: PayAskHost | undefined = phone ? undefined : bridge && {
    next: after => bridge.core.invoke('rays_ask', { after }),
    open: () => bridge.core.invoke('rays_open'),
    answer: (id, yes) => bridge.core.invoke('rays_answer', { id, yes }),
  };
  /** What a SOL is worth, for the amounts in its question: where the Exchange has it from. */
  const solPrices = () => network<{ solana?: unknown } | null>('exchange_market', { path: ordersPath }).then(page => page?.solana);
  provideAi(phone || !bridge ? undefined : {
    request: request => network('ai_request', { request }),
  });
  const displayKey = 'orien-wallet-2-appearance';
  function preferences(): Partial<Preferences> {
    try { return JSON.parse(localStorage.getItem(displayKey) ?? '{}') ?? {}; }
    catch { return {}; }
  }
  const view = setDisplay(new Display(preferences()));
  const { settings, t } = view;
  let downloads = $state<ImageDownloads>();
  if (bridge) setContext('save-image', (src: string) => downloads?.request(src));
  let generation = $state(0);
  let starting = $state(true);
  let unlocking = $state(false);
  let firstWallet = $state(false);
  let profile = $state.raw<Profile>();
  // Solana's balances, and apart from them its activity, which can take far longer.
  let tokens = $state.raw<SolanaBalances>();
  let payments = $state.raw<SolanaPayments>();
  let currency = $state<Unit>('ORN');
  let refreshing = $state(false);
  // False from opening a wallet until its first network read is back: until
  // then its activity is the copy saved last time, so a loader shows instead.
  let fresh = $state(false);
  let loadingTokens = $state(false);
  let loadingPayments = $state(false);
  let issue = $state('');
  // Generation protects the unlock session. Revision also retires requests on A → B → A.
  let revision = 0;

  $effect(() => {
    if (!profile) return;
    const { theme, language, hidden, filter, collapsed, chatText } = settings;
    try { localStorage.setItem(displayKey, JSON.stringify({ theme, language, hidden, filter, collapsed, chatText })); }
    catch { /* Appearance is optional. Wallet data never goes into local storage. */ }
  });

  // The exchange's alerts are sent from Rust: they follow the chosen language too.
  $effect(() => {
    const texts = engineTranslations(view);
    void bridge?.core.invoke('exchange_alert_language', { texts }).catch(() => {});
  });
  // So do the mini apps, which read it as window.orien.language.
  $effect(() => {
    const code = settings.language;
    if (!phone) void bridge?.core.invoke('app_language', { code }).catch(() => {});
  });

  const otherAssets = $derived.by((): Asset[] => {
    const mine = profile?.overview.address;
    if (mine && tokens?.owner === mine) {
      const activity = payments?.owner === mine ? payments.assets : undefined;
      return tokens.assets.map(({ unit, balance }) => {
        const read = activity?.find(asset => asset.unit === unit);
        const loading = !read && loadingPayments;
        return {
          unit, balance, loading, entries: read?.entries ?? [], next: read?.next, incomplete: read?.incomplete,
          notice: balance === null ? 'Balance unavailable. Refresh to try again.'
            : !loading && (read?.incomplete ?? true) ? 'Some recent activity is unavailable.' : undefined,
        };
      });
    }
    const loading = !!profile?.solanaAddress && loadingTokens;
    // The tab shows the unlock strip in place of this; Activity just stays empty.
    const notice = !profile?.solanaAddress ? t('Addresses locked on this device')
      : loading ? undefined : t('Not available');
    return (['SOL', 'USDC'] as const).map(unit => ({ unit, balance: null, entries: [], notice, loading }));
  });

  // `close` is false when the wallet opens again at once: opening retires the
  // old session itself, and a late 'lock' would close the new one.
  function lock(close = true) {
    ++revision;
    generation = 0;
    firstWallet = false;
    profile = undefined;
    tokens = payments = undefined;
    currency = 'ORN';
    view.expanded = false;
    issue = '';
    refreshing = loadingTokens = loadingPayments = fresh = false;
    if (close) void bridge?.core.invoke('lock').catch(() => {});
  }

  // The session ended or the wallet changed under the page. A computer has no
  // lock, so it opens again by itself; a second time within five seconds says
  // so instead of going round. An iPhone locks, as Face ID to open expects.
  let reopened = -Infinity;
  function ended(error: unknown = 'locked') {
    const now = performance.now();
    if (phone || now - reopened < 5_000) return error === 'locked' ? lock() : failure(error);
    reopened = now;
    lock(false);
    void unlock(true);
  }

  function failure(error: unknown) {
    lock();
    switch (error) {
      case 'locked': issue = phone ? 'Locked. Unlock to continue.' : 'Your wallet didn’t open. Try again.'; break;
      case 'missing': issue = phone ? 'The selected Orien wallet could not be found on this iPhone.' : 'The selected Orien wallet could not be found on this computer.'; break;
      case 'changed': issue = phone ? 'Your active wallet changed. Unlock to reload it.' : 'Your active wallet changed. Try again to reload it.'; break;
      case 'history': issue = 'Local history could not be read. Your files are unchanged.'; break;
      default: issue = 'Couldn’t read your Orien profile. Try again.';
    }
  }

  async function launch() {
    try {
      if (bridge && await bridge.core.invoke<boolean>('needs_setup').catch(() => false)) {
        firstWallet = true;
      } else {
        await unlock(true);
      }
    } finally { starting = false; }
  }

  async function unlock(automatic = false) {
    if (!bridge || unlocking || generation) return;
    unlocking = true;
    issue = '';
    try {
      const id = automatic ? await bridge.core.invoke<number | null>('auto_unlock').catch(() => null)
        : await bridge.core.invoke<number>('unlock');
      if (!id) return;
      generation = id;
      const initial = await bridge.core.invoke<Profile>('read_profile', { generation: id, owner: null, online: false });
      if (generation !== id) return;
      const saved = preferences();
      const prefs = new Display({ ...saved, language: saved.language || initial.language,
        hidden: initial.hidden || !!saved.hidden });
      Object.assign(settings, prefs.settings);
      fresh = false;
      profile = initial;
      void refresh();
      void readLockPref();
    } catch (error) {
      if (generation && error === 'empty') firstWallet = true;
      else failure(error);
    } finally { unlocking = false; }
  }

  let workspace = $state<Workspace>();
  let aiProgress = $state<AiProgress>();
  function manualRefresh() {
    if (!workspace?.refreshPage()) void refresh();
  }

  async function network<T>(command: 'list_exchanges' | 'open_exchange' | 'exchange_book' | 'exchange_mine' | 'exchange_buy' | 'exchange_sell' | 'exchange_cancel' | 'exchange_finish' | 'exchange_offers' | 'exchange_sellable' | 'exchange_post_offer' | 'exchange_take_offer' | 'exchange_cancel_offer' | 'exchange_finish_offer' | 'exchange_plan_buy' | 'exchange_update' | 'exchange_market' | 'exchange_claim_goal' | 'apps_request' | 'collection_preview' | 'community_request' | 'read_messages' | 'send_text' | 'chat_picture' | 'save_image' | 'save_postcard' | 'message_action' | 'miner' | 'rigs' | 'staking_now' | 'staking_positions' | 'staking_validators' | 'staking_check' | 'staking_send'
    | 'validator_page_read' | 'validator_page_save' | 'validator_picture_upload' | 'validator_picture_remove' | 'settings_request' | 'wallet_request' | 'ai_request',
    args: Record<string, unknown>): Promise<T> {
    if (!bridge || !profile) throw 'locked';
    const version = revision;
    try {
      const result = await bridge.core.invoke<T>(command, { generation, ...args });
      if (version !== revision) throw 'locked';
      return result;
    } catch (error) {
      if (version === revision && error === 'locked') ended();
      throw error;
    }
  }

  function readMessages<T>(viewer: number | null, query: MessageQuery) {
    return network<T>('read_messages', { viewer, query });
  }

  const stakeArgs = (order: Order) => order.action === 'commission'
    ? { action: 'commission', percent: order.percent }
    : order.action === 'add' ? { action: 'add', amount: order.amount }
    : { action: order.action, validator: order.validator, amount: order.amount };

  const manager: WalletManager = {
    receive: bridge && !phone ? async (update, signal) => {
      const version = revision;
      const token = crypto.getRandomValues(new Uint32Array(4)).join('-');
      const cancel = () => { void bridge.core.invoke('cancel_receiving', { token }).catch(() => {}); };
      signal.addEventListener('abort', cancel, { once: true });
      try {
        const progress = new bridge.core.Channel(step => {
          if (version === revision && !signal.aborted) update(step);
        });
        const created = await bridge.core.invoke<{ generation: number; address: string }>(
          'receive_wallets', { generation, owner: profile?.overview.address, token, progress });
        if (version !== revision) return;
        generation = created.generation;
        firstWallet = false;
        await controls.choose(created.address);
      } finally {
        signal.removeEventListener('abort', cancel);
      }
    } : undefined,
    ornApproval: owner => network('wallet_request', { owner, request: { kind: 'orn_approval_status' } }),
    manageTouchId: (owner, enabled) => network('wallet_request', { owner, request: { kind: 'touch_id_approval', enabled } }),
    manageOrnApproval: (owner, enabled) => network('wallet_request', { owner, request: { kind: 'orn_approval', enabled } }),
    add: (name, restore) => network('wallet_request', { owner: profile?.overview.address, request: { kind: 'add', name, restore } }),
    list: () => network('wallet_request', { owner: profile?.overview.address, request: { kind: 'list' } }),
    quote: (address, account) => network('wallet_request', { owner: profile?.overview.address, request: { kind: 'quote', address, account } }),
    change: request => network('wallet_request', { owner: profile?.overview.address, request }),
  };

  async function startWallet(name: string, restore: false | { account: number }) {
    if (!bridge || !firstWallet) throw 'locked';
    const version = revision;
    try {
      // A returning user can also reach this form after unlocking an empty legacy profile.
      let owner: string;
      if (generation) {
        owner = await bridge.core.invoke<string>('wallet_request', {
          generation, owner: null, request: { kind: 'add', name, restore },
        });
      } else {
        const created = await bridge.core.invoke<{ generation: number; address: string }>(
          'create_first_wallet', { name, restore });
        if (version !== revision) return;
        generation = created.generation;
        owner = created.address;
      }
      if (version !== revision) return;
      firstWallet = false;
      await controls.choose(owner);
    } catch (error) {
      if (version === revision && (error === 'locked' || error === 'changed')) failure(error);
      throw error;
    }
  }

  const sellable = () => network<Sellable>('exchange_sellable', { owner: profile?.overview.address });
  const controls: WalletControls = {
    portfolio: {
      profiles: term => payment('payment_profiles', { term }),
      picture: name => network('chat_picture', { name }),
      request: (owner, request) => payment('chain_request', { owner, request }),
      verifiedSolana(owner, address) {
        if (profile?.overview.address !== owner || profile.solanaAddress === address) return;
        tokens = payments = undefined;
        profile = { ...profile, solanaAddress: address };
      },
      refreshSolana: readTokens,
      history: () => network('exchange_market', { path: 'swaps/history' }),
      usdt: (owner, request) => payment('transfer', { owner, request }),
    },
    manager,
    settings: {
      request: request => network('settings_request', { request }),
    },
    sellable,
    // No Exchange and no mini apps on the iPhone, as in 1.x.
    exchanges: phone ? undefined : {
      list: () => network('list_exchanges', {}),
      open: id => network('open_exchange', { id }),
      orien: {
        book: () => network('exchange_book', { owner: profile?.overview.address }),
        mine: () => network('exchange_mine', { owner: profile?.overview.address }),
        buy: (orn, sol, refund, password, request) => network('exchange_buy', { owner: profile?.overview.address, orn, sol, refund, password, request: request ?? null }),
        sell: (serverId, orn, payout, password, batch) => network('exchange_sell', { owner: profile?.overview.address, serverId, orn, payout, password, batch: batch ?? null }),
        cancel: id => network('exchange_cancel', { owner: profile?.overview.address, id }),
        finish: (id, password) => network('exchange_finish', { owner: profile?.overview.address, id, password }),
        offers: () => network('exchange_offers', { owner: profile?.overview.address }),
        sellable,
        postOffer: (orn, sol, payout, password) => network('exchange_post_offer', { owner: profile?.overview.address, orn, sol, payout, password }),
        takeOffer: (offer, orn, sol, refund, password, batch) => network('exchange_take_offer', { owner: profile?.overview.address, offer, orn, sol, refund, password, batch: batch ?? null }),
        cancelOffer: (offer, password) => network('exchange_cancel_offer', { owner: profile?.overview.address, offer, password }),
        finishOffer: (id, password) => network('exchange_finish_offer', { owner: profile?.overview.address, id, password }),
        planBuy: (by, amount, limit, offer) => network('exchange_plan_buy', { owner: profile?.overview.address, by, amount, limit, offer: offer ?? null }),
        update: () => network('exchange_update', {}),
        market: path => network('exchange_market', { path }),
        claimGoal: () => network('exchange_claim_goal', {}),
      },
    },
    apps: phone ? undefined : {
      library: () => network('apps_request', { request: { kind: 'installed' } }),
      discover: () => network('apps_request', { request: { kind: 'discover' } }),
      artwork: path => network('apps_request', { request: { kind: 'artwork', path } }),
      words: (lang, ids, about) => network('apps_request', { request: { kind: 'words', lang, ids, about: about ?? null } }),
      sync: () => network('apps_request', { request: { kind: 'sync' } }),
      reorder: ids => network('apps_request', { request: { kind: 'reorder', ids } }),
      folder: () => network('apps_request', { request: { kind: 'folder' } }),
      manage: (kind, id) => network('apps_request', { request: { kind, id } }),
    },
    community: {
      request: (viewer, request) => network('community_request', { viewer, request }),
      draftMedia: asset => network('collection_preview', { asset }),
      refreshAfterTip: () => { void refresh(true); },
      picture: name => network('chat_picture', { name }),
    },
    miner: {
      command: action => network('miner', { action, owner: profile?.overview.address }),
      list: pairing => network('rigs', { action: { kind: 'list', pairing } }),
      edit: (viewer, change) => network('rigs', { action: { ...change, viewer } }),
      clear: (viewer, ids) => network('rigs', { action: { kind: 'clear', viewer, ids } }),
    },
    payments: {
      transfers: {
        swap: {
          max: (owner, asset, to) => payment('transfer', { owner, request: { kind: 'swap_max', asset, ...(to ? { to } : {}) } }),
          quote: (owner, asset, amount, to) => payment('transfer', { owner, request: { kind: 'swap_quote', asset, amount, ...(to ? { to } : {}) } }),
          approve: async (owner, id) => {
            const sent = await payment<TransferReceipt>('transfer', { owner, request: { kind: 'swap_approve', id } });
            follow(owner, sent, 'swap_status');
            return sent;
          },
          status: owner => payment('transfer', { owner, request: { kind: 'swap_status' } }),
        },
        setup: owner => payment('transfer', { owner, request: { kind: 'setup' } }),
        quote: (owner, asset, to, amount) => payment('transfer', { owner, request: { kind: 'quote', asset, to, amount } }),
        send: async (owner, id) => {
          const sent = await payment<TransferReceipt>('transfer', { owner, request: { kind: 'send', id } });
          follow(owner, sent, 'receipt');
          return sent;
        },
        receipt: owner => payment('transfer', { owner, request: { kind: 'receipt' } }),
      },
      quote: (amount, balance) => payment('payment_quote', { amount, balance }),
      search: (term, unit) => payment('find_recipients', { term, solana: unit !== 'ORN' }),
      pictures: addresses => payment('recipient_pictures', { addresses }),
      picture: name => network('chat_picture', { name }),
      submit: (owner, review) => payment('submit_payment', { owner, review }),
      save: (owner, address, name) => payment('save_recipient', { owner, address, name: name ?? null }),
      refreshContacts: owner => payment('refresh_contacts', { owner }),
    },
    staking: {
      now: () => network('staking_now', { owner: profile?.overview.address }),
      validators: () => network('staking_validators', {}),
      positions: addresses => network('staking_positions', { owner: profile?.overview.address, addresses }),
      check: order => network('staking_check', { owner: profile?.overview.address, ...stakeArgs(order) }),
      send: (order, password) => network('staking_send', { owner: profile?.overview.address, ...stakeArgs(order), password }),
      page: async () => {
        try { return await network('validator_page_read', { owner: profile?.overview.address }); }
        catch (error) { if (error === 'signed-out') return null; throw error; }
      },
      save: (_account, page) => network('validator_page_save', { owner: profile?.overview.address, ...page }),
      picture: (owner, data) => {
        // The selected wallet can change while the file is being read.
        if (owner !== profile?.overview.address) return Promise.reject('locked');
        return network('validator_picture_upload', { owner, data });
      },
      removePicture: owner => network('validator_picture_remove', { owner }),
    },
    messages: {
      // The Orien wrapper accepts the bundled Tauri origin. Live has an HTTP
      // referrer of its own and needs a host that allows the player subframe.
      youtube: location.protocol !== 'http:' ? 'orien' : import.meta.env.VITE_ORIEN_LIVE_VIDEO === 'true' ? 'direct' : undefined,
      inbox: viewer => readMessages(viewer, { kind: 'inbox' }),
      savePostcard: png => network('save_postcard', { png }),
      world: (viewer, district) => readMessages(viewer, { kind: 'world', district }),
      status: () => readMessages(null, { kind: 'status' }),
      thread: (viewer, chat, before, cursor, open) => readMessages(viewer, { kind: 'thread', chat, before, cursor, open }),
      search: (viewer, chat, term, before, lang) => readMessages(viewer, { kind: 'search', chat, term, before, lang }),
      people: (viewer, term, room) => readMessages(viewer, { kind: 'people', term, room }),
      action: (viewer, action) => network('message_action', { viewer, action }),
      send: request => network('send_text', { ...request, replyTo: request.replyTo ?? null, effect: request.effect ?? null, sticker: request.sticker ?? null, clientId: request.clientId ?? null }),
      picture: name => network('chat_picture', { name }),
    },
    async explore(query) {
      if (!bridge || !profile) throw 'locked';
      const version = revision;
      try {
        const result = await bridge.core.invoke('read_explorer', { generation, query });
        if (version !== revision) throw 'locked';
        return result;
      } catch (error) {
        if (version === revision && error === 'locked') ended();
        throw error;
      }
    },
    async balances() {
      if (!bridge || !profile || settings.hidden) return {};
      const version = revision;
      try {
        const balances = await bridge.core.invoke<Record<string, string>>('wallet_balances',
          { generation, owner: profile.overview.address });
        return version === revision ? balances : {};
      } catch (error) {
        if (version === revision && error === 'locked') ended();
        return {};
      }
    },
    async choose(owner) {
      if (!bridge || !generation || owner === profile?.overview.address) return;
      const version = ++revision;
      // Unmount previous wallet data and its QR before beginning the next read.
      profile = undefined;
      tokens = payments = undefined;
      refreshing = loadingTokens = loadingPayments = fresh = false;
      currency = 'ORN';
      view.expanded = false;
      try {
        const next = await bridge.core.invoke<Profile>('read_profile', { generation, owner, online: false });
        if (version !== revision) return;
        if (next.overview.address !== owner) return ended('changed');
        profile = next;
        void refresh();
      } catch (error) { if (version === revision) failure(error); }
    },
  };

  async function payment<T>(command: 'chain_request' | 'transfer' | 'payment_profiles' | 'find_recipients' | 'recipient_pictures' | 'payment_quote' | 'submit_payment' | 'save_recipient'
    | 'refresh_contacts',
    args: Record<string, unknown>): Promise<T> {
    if (!bridge || !profile || settings.hidden || (args.owner && args.owner !== profile.overview.address)) throw 'locked';
    const version = revision;
    try {
      const result = await bridge.core.invoke<T>(command, { generation, ...args });
      if (version !== revision) throw 'locked';
      return result;
    } catch (error) {
      if (version === revision && error === 'locked') ended();
      throw error;
    }
  }

  let readId = 0;
  async function refresh(force = false) {
    if (!bridge || !profile || (refreshing && !force)) return;
    const request = ++readId;
    const id = generation;
    const version = revision;
    const owner = profile.overview.address;
    refreshing = true;
    if (currency !== 'ORN') void readTokens();
    try {
      const result = await bridge.core.invoke<Profile>('read_profile', { generation: id, owner, online: true });
      if (version !== revision || request !== readId) return;
      if (result.overview.address !== owner) return ended('changed');
      const newAddress = result.solanaAddress !== profile.solanaAddress;
      if (newAddress) tokens = payments = undefined;
      profile = result;
      fresh = true;
      if (newAddress && currency !== 'ORN') void readTokens();
    } catch (error) { if (version === revision && request === readId) ended(error); }
    finally { if (version === revision && request === readId) refreshing = false; }
  }

  /** Whether a Solana read is for the wallet shown; if it isn't, the session starts again. */
  function current(result: Solana<unknown>) {
    if (result.owner === profile?.overview.address && result.address === profile.solanaAddress) return true;
    ended('changed');
    return false;
  }

  // Asked again while a read runs: what it is reading may be from before
  // whatever changed, so it reads once more.
  let tokensAgain = false;
  let paymentsAgain = false;

  // Resolves once the balances are in: the activity fills in by itself after.
  async function readTokens() {
    if (!bridge || !profile?.solanaAddress) return;
    void readPayments();
    if (loadingTokens) { tokensAgain = true; return; }
    const version = revision;
    loadingTokens = true;
    try {
      do {
        tokensAgain = false;
        const result = await bridge.core.invoke<SolanaBalances>('read_solana', { generation, owner: profile.overview.address });
        if (version !== revision || !current(result)) return;
        tokens = { ...result, assets: newerBalances(tokens?.address === result.address ? tokens.assets : undefined, result.assets) };
      } while (tokensAgain);
    } catch (error) {
      if (version !== revision) return;
      tokens = undefined;
      if (error === 'locked' || error === 'changed') ended(error);
    } finally { if (version === revision) loadingTokens = false; }
  }

  async function readPayments() {
    if (!bridge || !profile?.solanaAddress) return;
    if (loadingPayments) { paymentsAgain = true; return; }
    const version = revision;
    loadingPayments = true;
    try {
      do {
        paymentsAgain = false;
        const result = await bridge.core.invoke<SolanaPayments>('read_solana_activity', { generation, owner: profile.overview.address });
        if (version !== revision || !current(result)) return;
        payments = result;
      } while (paymentsAgain);
    } catch (error) {
      if (version !== revision) return;
      payments = undefined;
      if (error === 'locked' || error === 'changed') ended(error);
    } finally { if (version === revision) loadingPayments = false; }
  }

  /** After a Solana payment or swap: its balances are read again as soon as Solana confirms it. */
  let following = 0;
  function follow(owner: string, sent: TransferReceipt, kind: 'receipt' | 'swap_status') {
    const id = ++following;
    const version = revision;
    void followTransfer(sent, () => bridge!.core.invoke('transfer', { generation, owner, request: { kind } }),
      () => void readTokens(), () => id === following && version === revision);
  }

  function selectCurrency(unit: Unit) {
    currency = unit;
    if (unit !== 'ORN' && !tokens) void readTokens();
  }

  async function onFocus() {
    if (!generation || !bridge) return;
    const id = generation;
    try { await bridge.core.invoke('check_session', { generation: id }); }
    catch { if (id === generation) ended(); }
  }

  function shortcut(event: KeyboardEvent) {
    if (!generation || !(event.metaKey || event.ctrlKey)) return;
    switch (event.key.toLowerCase()) {
      case 'r': event.preventDefault(); manualRefresh(); break;
    }
  }

  // iPhone, with "Face ID to open" on: covered as the app is left (so the app
  // switcher shows nothing) and locked, then Face ID again on return, as 1.x.
  async function readLockPref() {
    if (!phone || !bridge || !generation) return;
    try {
      const device = await bridge.core.invoke<{ lock?: boolean }>('settings_request', { generation, request: { kind: 'device' } });
      lockOnOpen = !!device.lock;
    } catch { /* Keep the last known choice. */ }
  }

  function visibility() {
    if (!phone || unlocking) return;
    if (document.hidden) {
      if (generation && lockOnOpen) veiled = true;
      return;
    }
    if (!generation) { veiled = false; return; }
    void readLockPref().then(() => {
      if (lockOnOpen && generation) { lock(); void unlock(); }
      veiled = false;
    });
  }

  // The colour behind the page and around it (and the clock dark on a light
  // theme), so the moment the keyboard moves shows no band of another colour.
  let root = $state<HTMLDivElement>();
  $effect(() => {
    if (!phone || !bridge || !root) return;
    void settings.theme;
    const colour = getComputedStyle(root).backgroundColor.match(/\d+(\.\d+)?/g)?.map(Number) ?? [0, 0, 0];
    const [red = 0, green = 0, blue = 0] = colour;
    const light = (red * 299 + green * 587 + blue * 114) / 1000 > 140;
    void bridge.core.invoke('phone_backdrop', { red, green, blue, light }).catch(() => {});
  });

  onMount(() => {
    const keyboard = phone ? bridge?.event?.listen<number>('keyboard', event => { keyboardUp = event.payload > 0; }) : undefined;
    if (phone) document.addEventListener('visibilitychange', visibility);
    // iOS shows a pressed state (:active) only on pages that listen for touches.
    const touch = () => {};
    if (phone) document.addEventListener('touchstart', touch, { passive: true });
    void mainWindow?.isDecorated().then(decorated => { frameless = !decorated; });
    const startup = launch();
    const stopUpdates = !phone && bridge ? watchUpdates(
      command => bridge.core.invoke(command),
      () => starting || unlocking || firstWallet || !!workspace?.updateBlocked(),
      startup
    ) : undefined;
    const poll = setInterval(() => { if (document.hasFocus() && !document.hidden) void refresh(); }, 60_000);
    // Orders and offers keep moving whatever page is open: someone may take a sell offer while this wallet sits on another screen. Computers only.
    const keep = phone ? undefined : setInterval(() => {
      if (profile && !stepping) {
        stepping = true;
        void network('exchange_mine', { owner: profile.overview.address }).catch(() => undefined).finally(() => { stepping = false; });
      }
    }, 20_000);
    return () => {
      stopUpdates?.();
      clearInterval(poll);
      if (keep) clearInterval(keep);
      document.removeEventListener('visibilitychange', visibility);
      document.removeEventListener('touchstart', touch);
      void keyboard?.then(stop => stop()).catch(() => {});
    };
  });
  let stepping = false;
  let passportView = $state.raw<{ member?: import('../services/community.ts').Person; exchange?: boolean; stamp?: string }>();
  // A visible cover must work even if Live can't fetch another module after an update.
  const passportEnabled = import.meta.env.VITE_ORIEN_LIVE === 'true';
  if (passportEnabled) providePassport((member, exchange, stamp) => { passportView = { member, exchange, stamp }; }, new StampActivity());
  $effect(() => { if (!profile) passportView = undefined; });
</script>

<svelte:window onfocus={onFocus} onkeydown={shortcut}/>
<div class="orien" class:desktop={!phone} class:phone class:kb-up={keyboardUp} class:frameless bind:this={root}
  data-theme={settings.theme} lang={settings.language}>
  {#if frameless && mainWindow}<WindowControls window={mainWindow}/>{/if}
  {#if !profile && !phone}<div class="drag" data-tauri-drag-region></div>{/if}
  {#if veiled}<div class="veil" aria-hidden="true"><Mark size={46}/></div>{/if}
  {#if prompts}<PasswordPrompt host={prompts}/>{/if}
  {#if asks}<AiAsk host={asks} prices={solPrices} wait={typing.length > 0} allowed={() => aiProgress?.look()}/>
    <AiProgress bind:this={aiProgress} host={asks}/>{/if}
  {#if payAsks}<AppPay host={payAsks} wait={typing.length > 0} picture={name => network('chat_picture', { name })}
    settled={() => { void refresh(true); }}/>{/if}
  {#if profile}
    {@const account = controls.community && new Account(controls.community)}
    {#if bridge}
      <ImageDownloads bind:this={downloads} save={data => network<boolean>('save_image', { data })}
        legacy={png => network<boolean>('save_postcard', { png })}/>
    {/if}
    <Workspace bind:this={workspace} {controls} viewer={account?.you?.id} identity={account?.you} snapshot={{ ...profile, otherAssets, loading: !fresh }} onCurrency={selectCurrency}
      refreshWallet={() => refresh(true)} profileSaved={() => account?.refresh()}>
      {#snippet banner(pageBusy?: boolean, _wide?: boolean, beside?: Snippet)}
        {@const busy = pageBusy ?? (refreshing || loadingTokens)}
        <div class="tools">
          {#if pageBusy === undefined && profile?.historyLocal && !refreshing && currency === 'ORN'}<span>{t('Local history')}</span>{/if}
          {#if !phone}<button class="icon" disabled={busy} aria-label={t('Refresh')}
            title={t('Refresh') + (frameless ? ' (Ctrl+R)' : ' (⌘R)')} onclick={manualRefresh}><Refresh size={15} class={busy ? 'turn' : ''}/></button>{/if}
          {@render beside?.()}
          {#if passportEnabled && controls.community && account?.you && !passportView}
            <StampInbox viewer={account.you.id} open={() => passportView = { exchange: true }}/>
          {/if}
          {#if account}
            <AccountMenu {account} onWallets={() => workspace?.manageWallets()}
              onView={name => workspace?.showProfile(name)} onEdit={() => workspace?.editProfile()}
              onSignedOut={() => { workspace?.refreshPage(); }}/>
          {/if}
        </div>
      {/snippet}
    </Workspace>
    {#if passportEnabled && controls.community && account?.you}
      {#key account.you.id}
        <StampAlerts viewer={account.you.id} client={controls.community} paused={!!passportView || veiled || typing.length > 0}/>
      {/key}
    {/if}
    {#if passportEnabled && passportView}
      {#key account?.you?.id}
        <svelte:boundary>
          <Passport name={account?.you?.name || 'Visitor'} viewer={account?.you?.id} identity={account?.you} client={controls.community}
            viewProfile={(username: string) => { passportView = undefined; workspace?.showProfile(username); }}
            {...passportView} close={() => passportView = undefined}/>
          {#snippet failed(_error, reset)}
            <Modal title={t('Passport')} z={24} size="sm" close={() => passportView = undefined}>
              <div role="alert">{t('Passport sync unavailable')}</div>
              {#snippet footer()}<button class="action" onclick={reset}>{t('Try again')}</button>{/snippet}
            </Modal>
          {/snippet}
        </svelte:boundary>
      {/key}
    {/if}
  {:else if firstWallet}
    <div class="locked">
      <Mark size={42}/>
      <h1>ORIEN Wallet</h1>
      <div class="setup"><AddWallet first receive={manager.receive} save={startWallet}/></div>
    </div>
  {:else if starting || generation}
    <div class="empty"><Loading/></div>
  {:else}
    <div class="locked">
      <Mark size={42}/>
      <h1>ORIEN Wallet</h1>
      {#if import.meta.env.PROD && import.meta.env.VITE_ORIEN_LIVE === 'true'}
        <p>Live updates unavailable. Using the bundled interface.</p>
      {/if}
      <button class="action unlock" onclick={() => unlock()} disabled={unlocking || !bridge}>
        {#if phone}<ScanFace size={17}/>{/if}{unlocking ? 'Opening…' : phone ? 'Unlock' : 'Try again'}
      </button>
      {#if !bridge || issue}<p role="status">{bridge ? issue : 'Open the Orien Wallet 2.0 desktop app.'}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .setup { width: min(340px, 90vw); margin: 28px auto 0; text-align: left; }
  /* iPhone: the tab bar covers the home indicator's strip itself. */
  .phone { padding-bottom: 0; position: relative; }
  .phone .locked { padding-bottom: env(safe-area-inset-bottom); }
  .phone .unlock { min-height: 46px; padding-inline: 30px; font-size: 15px; border-radius: 10px; }
  .phone .tools { gap: 0; }
  .veil { position: absolute; inset: 0; z-index: 100; display: grid; place-items: center; background: var(--background); }
  .desktop { position: relative; }
  .frameless { --window-button: 42px; }
  .desktop.frameless :global(header[data-tauri-drag-region]) { padding-right: calc(3 * var(--window-button) + 14px); }
  @media (max-width: 1100px) { .frameless { --window-button: 36px; } }
  .drag { position: absolute; inset: 0 0 auto; height: 50px; }
  .locked { display: grid; justify-items: center; align-content: safe center; overflow-y: auto; height: 100%; text-align: center; }
  @font-face {
    font-family: 'Jost';
    src: url('../../../ui/fonts/Jost.ttf') format('truetype');
    font-weight: 100 900;
    font-display: swap;
  }
  .locked h1 { margin-top: 20px; font: 600 25px/1.2 'Jost', sans-serif; letter-spacing: .01em; }
  p, .tools { color: var(--dim); }
  p { font-size: 13px; line-height: 1.55; max-width: 285px; margin-top: 9px; }
  .unlock { background: var(--ink); color: var(--background); min-height: 35px; padding-inline: 23px; margin: 24px 0 10px; }
  .unlock:hover:enabled { background: var(--quiet); color: var(--background); }
  .tools { display: flex; align-items: center; font-size: 12px; gap: 3px; }
  .tools span { margin-right: 9px; white-space: nowrap; }
  .tools :global(.turn) { animation: turn 1.3s linear infinite; }
  @keyframes turn { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .tools :global(.turn) { animation: none; } }
</style>
