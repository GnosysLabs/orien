<script lang="ts">
  import { onMount, untrack, type Snippet } from 'svelte';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import './reset.css';
  import '../styles/base.css';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import { Account } from '../features/account/account.svelte.ts';
  import AccountMenu from '../features/account/AccountMenu.svelte';
  import Loading from '../components/Loading.svelte';
  import Workspace from '../features/home/Workspace.svelte';
  import type { Snapshot, WalletControls } from '../services/wallet.ts';
  import { community } from './community.ts';
  import { explore } from './explore.ts';
  import { messages } from './messages.ts';
  import { settings as service } from './settings.ts';
  import { key, saved } from './start.ts';
  import { packs } from './packs.svelte.ts';

  // The wallet's own pages in a browser, for everything on Orien Network. There is no wallet here:
  // no keys, no password, no payments. Signing in is the website's (one cookie for both).
  const view = setDisplay(new Display(saved()));
  const { settings, t } = view;
  $effect(() => {
    const { theme, language, collapsed, chatText } = settings;
    try { localStorage.setItem(key, JSON.stringify({ theme, language, collapsed, chatText })); } catch { /* Appearance is optional. */ }
  });

  const controls: WalletControls = { community, messages, settings: service, explore, choose() {}, balances: async () => ({}) };
  const account = new Account(community);
  let workspace = $state<Workspace>();

  // What the sidebar's dot and Nexus say about the network. The rest of a wallet's snapshot stays empty.
  let snapshot = $state.raw<Snapshot>({ loading: true, entries: [],
    overview: { address: '', balance: null, staked: null, answered: 0, validators: 0, epoch: 0, quorum: false } });
  async function pulse() {
    try {
      const { epoch, validators } = await explore({ kind: 'overview' }) as { epoch: number; validators: unknown[] };
      snapshot = { ...snapshot, loading: false, overview: { ...snapshot.overview, epoch, validators: validators.length, answered: validators.length, quorum: true, offline: false } };
    } catch { snapshot = { ...snapshot, loading: false, overview: { ...snapshot.overview, quorum: false, offline: true } }; }
  }

  // The open page is in the address (/portal/#messages), so a link opens it and Back goes back.
  const named = () => location.hash.slice(1).split('/')[0]!;
  let settled = false;
  function onpage(page: string | undefined) {
    if (!page) return;
    const name = page.toLowerCase();
    document.title = (page === 'OrienTube' ? page : t(page as 'Community')) + ' · Orien Portal';
    if (!settled) return;
    if (named() !== name) history.pushState(null, '', '#' + name);
  }
  function follow() { workspace?.visit(named() || 'community'); }

  // The website around the Portal has the same account and the same language: each follows the other.
  const site = window as Window & { __orienLang?: string; __orienSetLang?: (code: string) => void };
  const ACCOUNT = 'orien-market-account';
  function signed() { window.dispatchEvent(new Event(ACCOUNT)); }
  /** The site's sign-in opens over the page. */
  const signIn = site.document.querySelector('header [aria-label="Pages"]') ? () => { window.dispatchEvent(new Event('orien-sign-in')); } : undefined;
  let spoke = settings.language;
  $effect(() => {
    const { language } = settings;
    if (language === spoke) return;
    spoke = language;
    if (site.__orienLang !== language) site.__orienSetLang?.(language);
  });
  let away = 0;
  // Who is signed in comes first, so a member never sees a page's Members only card go by. A slow line doesn't hold it up for long.
  let ready = $state(false);
  $effect(() => { if (account.you !== undefined) ready = true; });
  $effect(() => {
    if (!workspace || settled) return;
    if (named() && !untrack(() => workspace!.visit(named()))) history.replaceState(null, '', location.pathname);
    settled = true;
  });
  onMount(() => {
    void account.refresh();
    const enough = setTimeout(() => ready = true, 2500);
    void pulse();
    const timer = setInterval(() => { if (!document.hidden) void pulse(); }, 60_000);
    // Signing in or out on another tab of the site counts here as well.
    const seen = () => {
      if (document.hidden) { away = Date.now(); return; }
      if (away && Date.now() - away > 5_000) signed();
    };
    document.addEventListener('visibilitychange', seen);
    // Words still being written, or a video still uploading, aren't lost to a closed tab.
    const heard = () => { void account.refresh(); };
    window.addEventListener(ACCOUNT, heard);
    const speaks = (event: Event) => {
      const code = (event as CustomEvent<string>).detail;
      if (code in packs) settings.language = spoke = code;
    };
    window.addEventListener('orien-lang-change', speaks);
    const leaving = (event: BeforeUnloadEvent) => { if (workspace?.updateBlocked()) event.preventDefault(); };
    window.addEventListener('beforeunload', leaving);
    return () => {
      clearInterval(timer);
      clearTimeout(enough);
      document.removeEventListener('visibilitychange', seen);
      window.removeEventListener(ACCOUNT, heard);
      window.removeEventListener('orien-lang-change', speaks);
      window.removeEventListener('beforeunload', leaving);
    };
  });
</script>

<svelte:window onpopstate={follow}/>
<div class="orien portal" data-theme={settings.theme} lang={settings.language}>
  {#if ready}
  <Workspace bind:this={workspace} {controls} {snapshot} {onpage} {signIn} viewer={account.you?.id} identity={account.you}
    refreshWallet={async () => {}} profileSaved={signed}>
    {#snippet banner(busy: boolean = false, _wide?: boolean, beside?: Snippet)}
      <div class="tools">
        <button class="icon" disabled={busy} aria-label={t('Refresh')} title={t('Refresh')} onclick={() => workspace?.refreshPage()}><Refresh size={15} class={busy ? 'turn' : ''}/></button>
        {@render beside?.()}
        <AccountMenu {account} onWallets={() => workspace?.manageWallets()} onView={name => workspace?.showProfile(name)}
          onEdit={() => workspace?.editProfile()} onSignedOut={() => { signed(); workspace?.refreshPage(); }}/>
      </div>
    {/snippet}
  </Workspace>
  {:else}<div class="empty"><Loading/></div>{/if}
</div>

<style>
  @font-face {
    font-family: 'Jost';
    src: url('../../../ui/fonts/Jost.ttf') format('truetype');
    font-weight: 100 900;
    font-display: swap;
  }
  .portal { position: relative; height: calc(100vh - var(--site-bar, 0px)); height: calc(100dvh - var(--site-bar, 0px)); }
  .tools { display: flex; align-items: center; font-size: 12px; gap: 3px; color: var(--dim); }
  .tools :global(.turn) { animation: turn 1.3s linear infinite; }
  @keyframes turn { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .tools :global(.turn) { animation: none; } }
</style>
