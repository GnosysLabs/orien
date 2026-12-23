<script lang="ts">
  import type { Identity } from '../account/account.svelte.ts';
  import { onMount, type Snippet } from 'svelte';
  import type { Label, Template } from '../../labels.ts';
  import type { Snapshot, WalletControls } from '../../services/wallet.ts';
  import { walletProblem, type OrnApproval } from '../../services/management.ts';
  import Wallets from './Wallets.svelte';
  import Wallet from '@lucide/svelte/icons/wallet';
  import LinkDevice from './LinkDevice.svelte';
  import SettingsIcon from '@lucide/svelte/icons/settings';
  import MonitorSmartphone from '@lucide/svelte/icons/monitor-smartphone';
  import Palette from '@lucide/svelte/icons/palette';
  import Globe from '@lucide/svelte/icons/globe';
  import Lock from '@lucide/svelte/icons/lock';
  import Bell from '@lucide/svelte/icons/bell';
  import HandHeart from '@lucide/svelte/icons/hand-heart';
  import Monitor from '@lucide/svelte/icons/monitor';
  import Puzzle from '@lucide/svelte/icons/puzzle';
  import Bot from '@lucide/svelte/icons/bot';
  import Code from '@lucide/svelte/icons/code-xml';
  import BookOpen from '@lucide/svelte/icons/book-open';
  import Bug from '@lucide/svelte/icons/bug';
  import Info from '@lucide/svelte/icons/info';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChatText from '../../components/ChatText.svelte';
  import Check from '@lucide/svelte/icons/check';
  import { display, packs, themes, type Theme } from '../../preferences.svelte.ts';
  import { enabled as chimeOn, chime as playChime } from '../community/rewards.ts';
  import Blocks from './Blocks.svelte';
  import type { CommunityClient } from '../../services/community.ts';
  import { settingsProblem, type Device, type DeviceKey, type SettingsService } from '../../services/settings.ts';
  import ConnectAi from './ConnectAi.svelte';
  import Referrals from './Referrals.svelte';
  import Report from './Report.svelte';
  import Guide from './Guide.svelte';
  import ProfileEditor from './ProfileEditor.svelte';
  import UserRound from '@lucide/svelte/icons/user-round';
  import chrome from '../../../../ui/browsers/chrome.png';
  import firefox from '../../../../ui/browsers/firefox.png';
  import edge from '../../../../ui/browsers/edge.png';
  import brave from '../../../../ui/browsers/brave.png';
  import pkg from '../../../package.json';
  import { phone, portal } from '../../platform.ts';

  let { menu, banner, snapshot, controls, refreshWallet, service, community, section = $bindable(), onProfileSaved, identity, accountId }: {
    identity?: Identity | null; accountId?: number;
    snapshot: Snapshot; controls?: WalletControls; refreshWallet: () => Promise<void> | undefined;
    menu: Snippet; banner?: Snippet<[boolean?, boolean?]>;
    service?: SettingsService; community?: CommunityClient; section?: string; onProfileSaved?: () => void;
  } = $props();
  const view = display();
  const { settings, t, format } = view;

  type Page = 'profile' | 'wallets' | 'link' | 'appearance' | 'language' | 'privacy' | 'notify' | 'referrals' | 'computer'
    | 'extensions' | 'ai' | 'developers' | 'guide' | 'report' | 'about';
  // iPhone: nothing about this computer, browser extensions, AI apps or mini apps.
  const desktopOnly: Page[] = ['computer', 'extensions', 'ai', 'developers'];
  // In a browser: nothing about a wallet, this computer or the app itself.
  const appOnly: Page[] = ['wallets', 'link', 'notify', 'computer', 'extensions', 'ai', 'developers', 'guide'];
  const sections: { id: Page; title: Label; icon: typeof Palette }[] = ([
    { id: 'profile', title: 'Edit Profile', icon: UserRound },
    { id: 'wallets', title: 'Wallets', icon: Wallet },
    { id: 'link', title: 'Link a new device', icon: MonitorSmartphone },
    { id: 'appearance', title: 'Appearance', icon: Palette },
    { id: 'language', title: 'Language', icon: Globe },
    { id: 'privacy', title: 'Privacy and security', icon: Lock },
    { id: 'notify', title: 'Notifications', icon: Bell },
    { id: 'referrals', title: 'Referrals', icon: HandHeart },
    { id: 'computer', title: 'This computer', icon: Monitor },
    { id: 'extensions', title: 'Browser Extensions', icon: Puzzle },
    { id: 'ai', title: 'Connect your AI', icon: Bot },
    { id: 'developers', title: 'Developers', icon: Code },
    { id: 'guide', title: 'User Guide', icon: BookOpen },
    { id: 'report', title: 'Report a Problem', icon: Bug },
    { id: 'about', title: 'About', icon: Info },
  ] as { id: Page; title: Label; icon: typeof Palette }[]).filter(s => (!phone || !desktopOnly.includes(s.id)) && (!portal || !appOnly.includes(s.id)));
  // iPhone: the sections as a list first, then one section at a time.
  let listing = $state(phone);
  let page = $state<Page>('appearance');
  $effect(() => {
    if (section && sections.some(s => s.id === section)) { choose(section as Page); section = undefined; }
  });
  let social = $state(false);
  let guideOpen = $state(false);
  const current = $derived(sections.find(s => s.id === page)!);

  let main = $state<HTMLElement>();
  let walletPanel = $state<Wallets>();
  let aiPanel = $state<ConnectAi>();
  let reload = $state(0);
  let problem = $state('');
  let device = $state.raw<Device>();
  let loading = $state(false);
  let deviceError = $state('');
  let changing = $state<DeviceKey>();
  let checking = $state(false);
  let approving = $state(false);
  let approval = $state<OrnApproval | null>();
  let approvalError = $state('');
  let approvalReload = $state(0);
  const approvalOwner = $derived(page === 'privacy' && snapshot.payment?.approval === 'device'
    && controls?.manager?.manageOrnApproval && controls.manager.ornApproval ? snapshot.overview.address : undefined);
  let chime = $state(chimeOn());
  let translate = $state<boolean | null>(null);
  let showBlocks = $state(false);
  let viewer = $state<number | null>(null);
  let translateBusy = $state(false);
  let translationError = $state<Label>();

  $effect(() => {
    const owner = approvalOwner;
    const read = controls?.manager?.ornApproval;
    approvalReload;
    approval = undefined;
    approvalError = '';
    if (!owner || !read) return;
    let active = true;
    void read(owner).then(value => {
      if (active) approval = value;
    }, error => {
      if (active) approvalError = walletProblem(error, t);
    });
    return () => { active = false; };
  });

  async function changeApproval(enabled: boolean) {
    const owner = approvalOwner;
    const manage = approval?.touchId ? controls?.manager?.manageTouchId : controls?.manager?.manageOrnApproval;
    if (approving || !owner || !approval || !manage) return;
    approving = true;
    problem = '';
    try {
      await manage(owner, enabled);
      if (approvalOwner === owner && approval) {
        approval = { ...approval, enabled, temporary: false };
      }
    } catch (error) {
      if (approvalOwner === owner && error !== 'Cancelled.') problem = walletProblem(error, t);
    } finally { approving = false; }
  }

  function setChime(on: boolean) {
    problem = '';
    try {
      localStorage.setItem('rays-chime', on ? 'on' : 'off');
      chime = on;
      if (on) playChime(true);
    } catch { problem = t(settingsProblem('storage')); }
  }

  async function loadDevice() {
    if (!service || loading || changing || checking) return;
    loading = true; deviceError = '';
    try { device = await service.request({ kind: 'device' }); }
    catch (e) { deviceError = t(settingsProblem(e)); }
    finally { loading = false; }
  }
  onMount(() => { void loadDevice(); });

  async function changeDevice(key: DeviceKey, on: boolean) {
    if (!service || !device || changing || loading) return;
    changing = key; deviceError = '';
    try {
      device = await service.request({ kind: 'set', key, on });
      if (device[key] !== on) deviceError = t('Couldn’t save the setting. Try again.');
    } catch (e) { deviceError = t(settingsProblem(e)); }
    finally { changing = undefined; }
  }

  async function update(install: boolean) {
    if (!service || !device || checking || loading || changing) return;
    checking = true; deviceError = '';
    try {
      const result = await service.request({ kind: 'update', install });
      device = { ...device, update: result };
    } catch (e) { deviceError = t(settingsProblem(e)); }
    finally { checking = false; }
  }

  async function loadTranslation() {
    if (!community || translateBusy) return;
    translateBusy = true; translationError = undefined; translate = viewer = null;
    try {
      const board = await community.request(null, { kind: 'board' });
      viewer = board.you?.id ?? null;
      translate = viewer ? (await community.request(viewer, { kind: 'preference' })).on
        : localStorage.getItem('translate') !== 'off';
    } catch (e) { translationError = settingsProblem(e); }
    finally { translateBusy = false; }
  }

  async function setTranslate(on: boolean) {
    if (!community || translateBusy) return;
    translateBusy = true; translationError = undefined;
    try {
      if (viewer) await community.request(viewer, { kind: 'set_translation', on });
      try { localStorage.setItem('translate', on ? 'on' : 'off'); }
      catch { if (!viewer) throw 'storage'; }
      translate = on;
    } catch (e) { translationError = settingsProblem(e); }
    finally { translateBusy = false; }
  }

  export function refresh() {
    problem = '';
    if (page === 'wallets') { void walletPanel?.refresh(); void refreshWallet(); }
    if (page === 'profile' || page === 'referrals') reload++;
    if (page === 'language') void loadTranslation();
    if (page === 'ai') aiPanel?.refresh();
    void loadDevice();
  }

  // Opening or leaving a guide or Social Links swaps the whole column, so
  // start the new view at its top instead of keeping the old scroll spot.
  $effect(() => { void page; void social; void guideOpen; if (main) main.scrollTop = 0; });

  function choose(id: Page) {
    showBlocks = false;
    page = id; social = false; guideOpen = false; problem = fallback = '';
    listing = false;
    if (id === 'language') void loadTranslation();
    if (device && ['privacy', 'computer', 'developers', 'notify', 'about'].includes(id)) void loadDevice();
  }

  async function go(url: string) {
    problem = '';
    try {
      if (community && service) await community.request(null, { kind: 'open', url });
      else {
        const link = document.createElement('a');
        link.href = url; link.rel = 'noopener noreferrer'; link.target = '_blank'; link.click();
      }
    } catch { problem = format('Couldn’t open {0}.', url); }
  }

  let fallback = $state('');
  async function extension(name: string, url: string) {
    problem = fallback = '';
    if (!service) return go(url);
    try { await service.request({ kind: 'extension', browser: name }); }
    catch (e) {
      if (e === 'browser') { problem = format('Couldn’t open {0}.', name); fallback = url; }
      else problem = t(settingsProblem(e));
    }
  }

  const STORE = 'https://chromewebstore.google.com/detail/orien-wallet/oogifphigefggbdlcomcohbjfbgomcmn';
  const browsers = [
    { name: 'Chrome', note: 'Opens the Chrome Web Store: click Add to Chrome', url: STORE, icon: chrome },
    { name: 'Firefox', note: "Opens Firefox's add-on store: click Add to Firefox", url: 'https://addons.mozilla.org/firefox/addon/orien-wallet/', icon: firefox },
    { name: 'Edge', note: 'Opens the Chrome Web Store: allow other stores, then add it', url: STORE, icon: edge },
    { name: 'Brave', note: 'Opens the Chrome Web Store: click Add to Brave', url: STORE, icon: brave },
  ] as const;
  const socials = [
    { name: 'Discord', url: 'https://discord.gg/5FFRZAw3u9', color: '#5865f2' },
    { name: 'X', url: 'https://x.com/OrienNetwork', color: '#000' },
    { name: 'YouTube', url: 'https://www.youtube.com/@OrienNetwork', color: '#ff0000' },
  ];
</script>

{#snippet toggle(title: Label, note: string, on: boolean, change: (on: boolean) => void, disabled = false)}
  <label class="row" class:off={disabled}>
    <span class="txt"><b>{t(title)}</b><small>{note}</small></span>
    <input type="checkbox" class="switch" checked={on} {disabled} onchange={e => {
      const next = e.currentTarget.checked;
      e.currentTarget.checked = on;
      change(next);
    }}/>
  </label>
{/snippet}

{#snippet preference(key: DeviceKey, title: Label, note: string)}
  {#if device && device[key] !== null}
    {@const unavailable = page === 'notify' && device.systemAlerts === false && !device[key]}
    {@render toggle(title, changing === key ? t('Saving…') : note, !!device[key], on => changeDevice(key, on), unavailable || !!changing || loading || checking)}
  {:else if device && key === 'login'}
    <p class="problem" role="alert">{t(settingsProblem('login'))}</p>
  {/if}
{/snippet}

{#snippet updates()}
  {#if device}
    <div class="row">
      <span class="txt"><b>{t('Version')} {device.version}{device.live ? ' Live' : ''}</b>
        <small role="status">
          {#if checking}{t('Checking for updates')}…
          {:else if device.update?.installed}{format('Version {0} installed. Quit and reopen the app to use it.', device.update.version)}
          {:else if device.update?.version}{format('Version {0} is available.', device.update.version)} {device.live ? t('Live builds use your local code.') : ''}
          {:else if device.update?.current}{t("You're up to date")}
          {:else if device.update?.failed}{t('Update failed, try again')}
          {/if}
        </small>
      </span>
      {#if !device.update?.installed}
        {@const install = !!device.update?.version && !device.live}
        <button class="action" disabled={checking || loading || !!changing} onclick={() => update(install)}>{t(install ? 'Install update' : 'Check for updates')}</button>
      {/if}
    </div>
  {/if}
{/snippet}

<div class="settings">
  <header data-tauri-drag-region>
    {#if phone && !listing}
      <!-- On the iPhone a section opens over the list; Back returns to it. -->
      <button class="icon back" aria-label={t('Back')}
        onclick={() => { if (social || guideOpen) { social = false; guideOpen = false; } else listing = true; }}><ChevronLeft size={20}/></button>
    {:else}{@render menu()}{/if}
    <!-- iPhone: an open section names the bar, as iOS's do. -->
    <h1><SettingsIcon size={17}/>{phone && !listing ? t(social ? 'Social Links' : current.title) : t('Settings')}</h1>
    <div class="drag" data-tauri-drag-region></div>
    {@render banner?.()}
  </header>
  <div class="split" class:phone class:listing>
    {#if !phone || listing}
    <nav aria-label={t('Settings')}>
      {#each sections as s}
        <button aria-label={t(s.title)} title={phone ? undefined : t(s.title)} class:on={!phone && page === s.id} aria-current={!phone && page === s.id ? 'page' : undefined} onclick={() => choose(s.id)}>
          <s.icon size={phone ? 19 : 16}/><span>{t(s.title)}</span>{#if phone}<ChevronRight size={16}/>{/if}
        </button>
      {/each}
    </nav>
    {/if}
    {#if !phone || !listing}
    <main bind:this={main}>
      <div class="col">
        <div class="head">
          {#if (social || guideOpen) && !phone}
            <button class="icon" aria-label={t('Back')} onclick={() => { social = false; guideOpen = false; }}><ChevronLeft size={16}/></button>
          {/if}
          <h2>{t(social ? 'Social Links' : current.title)}</h2>
        </div>

        {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
        {#if !service && ['profile', 'link', 'privacy', 'notify', 'referrals', 'computer', 'developers', 'report'].includes(page)}
          <p class="lede">{t('Open the desktop app to use this setting.')}</p>
        {:else if service && ['privacy', 'notify', 'computer', 'developers', 'about'].includes(page)}
          {#if deviceError}
            <p class="problem" role="alert">{deviceError}</p><button class="action retry" onclick={loadDevice}>{t('Try again')}</button>
          {:else if !device && loading}<p class="lede">{t('Loading…')}</p>{/if}
        {/if}
        {#if page === 'profile'}
          {#if service}{#key reload}<ProfileEditor {service} picture={community?.picture} {community} onSaved={onProfileSaved}/>{/key}{/if}

        {:else if page === 'wallets'}
          {#if settings.hidden}
            <p class="lede">{t('Show balance')} → {t('Manage wallets')}</p>
          {:else if controls?.manager}
            <Wallets bind:this={walletPanel} {identity} manager={controls.manager} {snapshot} {service} {refreshWallet}
              choose={address => controls?.choose(address)} onChanged={onProfileSaved}/>
          {:else}
            <p class="lede">{t('Open the desktop app to use this setting.')}</p>
          {/if}

        {:else if page === 'link'}
          {#if service}<LinkDevice {service}/>{/if}

        {:else if page === 'appearance'}
          <p class="lede">{phone ? t('Choose a theme for this iPhone.' as Label) : t('Choose a theme for this computer.')}</p>
          <div class="themes">
            {#each Object.entries(themes) as [key, name]}
              {@const theme = key as Theme}
              <button class="theme orien" data-theme={theme} aria-pressed={settings.theme === theme}
                onclick={() => settings.theme = theme}>
                <span class="name">
                  {t(name)}
                  {#if settings.theme === theme}<Check size={14}/>{/if}
                  <span class="swatches" aria-hidden="true"><i></i><i></i><i></i></span>
                </span>
              </button>
            {/each}
          </div>
          <div class="group">
            <div class="row sizes"><span class="txt"><b>{t('Chat text size')}</b></span><ChatText/></div>
            {@render toggle('Rays chime', t('A soft bell when you earn or give Rays'), chime, setChime)}
          </div>

        {:else if page === 'language'}
          <div class="group">
            {@render toggle('Translate messages', t(viewer ? 'Translate messages and posts into your selected language across your Network account.' : 'Translate public posts on this device. Sign in under Edit Profile to sync with Messages.'),
              !!translate, setTranslate, !community || translate === null || translateBusy)}
            {#if translationError}<p class="problem" role="alert">{t(translationError)}</p><button class="action" onclick={loadTranslation}>{t('Try again')}</button>{/if}
            {#each Object.entries(packs) as [code, pack]}
              <button class="row" aria-pressed={settings.language === code} onclick={() => settings.language = code} lang={code}>
                <span class="txt"><b>{pack.name}</b></span>
                {#if settings.language === code}<Check size={15}/>{/if}
              </button>
            {/each}
          </div>

        {:else if page === 'privacy' && device}
          <div class="group">
            {#if phone && device.lockAvailable !== false}
              {@render preference('lock', 'Lock on startup', t('Require authentication when you open the app. You can lock the wallet manually at any time.'))}
            {/if}
            {#if approvalOwner && approval !== null}
              {#if approval}
                {@const name = snapshot.walletName || t('Your wallet')}
                {@const note = approval.touchId
                  ? format('Save the password for “{0}” in Keychain to approve payments, sign-ins and other signatures.', name)
                  : approval.temporary
                    ? format('For “{0}”, the password is saved only for this session. Turn this on to keep it after restarting.', name)
                    : phone
                      ? format('Send ORN from “{0}” with just Face ID.' as Template, name)
                      : !approval.windows
                        ? format('Send ORN from “{0}” with just Touch ID or your Mac password.', name)
                        : format('Send ORN from “{0}” without typing your wallet password, even after restarting.', name)}
                {@render toggle(approval.touchId ? 'Use Touch ID' : 'Remember wallet password',
                  approving ? t('Saving…') : note, approval.enabled, changeApproval, approving)}
              {:else}
                <div class="row">
                  <span class="txt"><b>{t(!phone && device.lockAvailable ? 'Use Touch ID' : 'Remember wallet password')}</b><small role="status">{approvalError || t('Loading…')}</small></span>
                  {#if approvalError}<button class="action" onclick={() => approvalReload++}>{t('Try again')}</button>{/if}
                </div>
              {/if}
            {/if}
            {#if !phone && !portal}{@render preference('sync', 'Keep apps in your account', t('Sync supported mini-app data with your Orien Network account. Apps loaded from local folders stay on this computer.'))}{/if}
            {#if community && accountId}
              <button class="row" aria-haspopup="dialog" onclick={() => showBlocks = true}>
                <span class="txt"><b>{t('Manage blocks')}</b></span><ChevronRight size={15}/>
              </button>
            {/if}
          </div>

        {:else if page === 'notify' && device}
          <p class="lede">{phone ? t('Get notifications on this iPhone, even when Orien Wallet is closed.' as Label) : t(device.systemAlerts === false
            ? 'System notifications aren’t available in this build. You can still see activity in the app.'
            : 'Get notifications while Orien Wallet is running. Names, amounts and message text stay hidden.')}</p>
          <div class="group">
            {@render preference('received', 'ORN received', t('Incoming ORN payments to the selected wallet'))}
            {@render preference('mining', 'Mining rewards', t('New mining rewards for the selected wallet'))}
            {@render preference('staking', 'Staking rewards', t('New staking rewards for the selected wallet'))}
            {@render preference('messages', 'Messages', t('Unread direct and group messages on Orien Network'))}
            {@render preference('community', 'Community', t('New replies, reactions and other Network activity'))}
          </div>

        {:else if page === 'referrals'}
          {#if service}{#key reload}<Referrals {service} onSignedIn={onProfileSaved}/>{/key}{/if}

        {:else if page === 'computer' && device}
          <div class="group">
            {@render preference('login', 'Open at login', t('Start Orien Wallet when you log in'))}
            {@render preference('background', 'Keep running when closed', t('Close to the tray or menu bar. While mining, the wallet always stays open. Choose Quit to exit.'))}
            {@render preference('updates', device.live ? 'Check for updates' : 'Update automatically', t(device.live ? 'Live builds use your local code.' : 'Install signed updates at startup or after 10 minutes of inactivity.'))}
            {@render preference('awake', 'Keep this computer awake', t('Prevent idle sleep even when you’re not mining. The screen can still turn off.'))}
            {@render updates()}
          </div>

        {:else if page === 'extensions'}
          {#if problem && fallback}<button class="action retry" onclick={() => go(fallback)}>{t('Open store in default browser')}</button>{/if}
          <p class="lede">{t('Choose your browser. The extension needs Wallet 1.x running on this computer to connect.')}</p>
          <div class="group">
            {#each browsers as b}
              <button class="row" onclick={() => extension(b.name, b.url)}>
                <img class="browser" src={b.icon} alt="" width="34" height="34"/>
                <span class="txt"><b>{b.name}</b><small>{t(b.note)}</small></span><ExternalLink size={14}/>
              </button>
            {/each}
          </div>

        {:else if page === 'ai'}
          <ConnectAi bind:this={aiPanel}/>

        {:else if page === 'developers'}
          <p class="lede">{t('Build mini apps for Orien Wallet and try them here before you submit them.')} {t('Developer Mode is shared with Wallet 1.x.')}</p>
          <div class="group">
            {@render preference('developer', 'Developer Mode', t('Load mini apps from a folder on this computer, in Apps, to test them') + ' · ' + t('Only open projects you trust.'))}
            <button class="row" onclick={() => go('https://orien.network/developers/apps/')}>
              <span class="txt"><b>{t('How to build an app')}</b></span><ExternalLink size={14}/>
            </button>
          </div>

        {:else if page === 'guide'}
          <Guide bind:open={guideOpen}/>

        {:else if page === 'report'}
          {#if service}<Report {service}/>{/if}

        {:else if page === 'about' && social}
          <div class="group">
            {#each socials as s}
              <button class="row" onclick={() => go(s.url)}>
                <span class="badge" style:background={s.color}>{s.name[0]}</span>
                <span class="txt"><b>{s.name}</b></span><ExternalLink size={14}/>
              </button>
            {/each}
          </div>

        {:else if page === 'about'}
          <div class="group">
            {#if portal}<!-- Always the newest: it comes with the website. -->{:else if service && !phone}{@render updates()}{:else}<div class="row">{t('Version')} {device?.version ?? pkg.version}</div>{/if}
            <button class="row" onclick={() => go('https://orien.network/')}><span class="txt"><b>{t('Official Website')}</b></span><ExternalLink size={14}/></button>
            <button class="row" onclick={() => social = true}><span class="txt"><b>{t('Social Links')}</b></span><ChevronRight size={15}/></button>
            <button class="row" onclick={() => go('https://orien.network/privacy/')}><span class="txt"><b>{t('Privacy policy')}</b></span><ExternalLink size={14}/></button>
            <button class="row" onclick={() => go('https://orien.network/terms/')}><span class="txt"><b>{t('Terms of service')}</b></span><ExternalLink size={14}/></button>
          </div>
          <p class="credit">{t('Robot avatars')} · <button class="link" onclick={() => go('https://bottts.com/')}>Bottts</button> · Pablo Stanley · <button class="link" onclick={() => go('https://www.dicebear.com/styles/bottts-neutral/')}>DiceBear</button></p>
        {/if}
      </div>
    </main>
    {/if}
  </div>
</div>

{#if showBlocks && accountId && community}
  {#key accountId}
    <Blocks client={community} viewer={accountId} close={() => showBlocks = false}/>
  {/key}
{/if}

<style>
  .settings { height: 100%; display: grid; grid-template-rows: 50px minmax(0, 1fr); font-size: 13px; }
  header, h1 { display: flex; align-items: center; gap: 9px; }
  header { border-bottom: 1px solid var(--stroke); padding: 0 20px 0 var(--traffic, 26px); color: var(--dim); }
  .drag { flex: 1; align-self: stretch; }
  h1 { color: var(--ink); font-weight: 540; font-size: 13px; }
  .split { margin-left: var(--inset, 0px); display: grid; grid-template-columns: 220px minmax(0, 1fr); min-height: 0; }
  nav { overflow-y: auto; padding: 14px 10px; border-right: 1px solid var(--stroke); display: flex; flex-direction: column; gap: 1px; }
  nav button { display: flex; align-items: center; gap: 11px; min-height: 34px; flex: none; padding: 7px 10px; border-radius: 6px; color: var(--dim); text-align: left; }
  nav button :global(svg) { flex: none; }
  nav button:hover { color: var(--ink); background: var(--surface); }
  nav button.on { color: var(--ink); background: var(--selected); font-weight: 530; }
  /* Text keeps the gutter; dividing lines reach both edges and the page uses the full width. */
  main { overflow-y: auto; --gutter: clamp(22px, 4vw, 56px); padding: 26px var(--gutter) 40px; }
  .head { display: flex; align-items: center; gap: 6px; margin-bottom: 14px; min-height: 30px; }
  h2 { margin-right: auto; font-size: 20px; font-weight: 600; letter-spacing: -.02em; }
  .lede { color: var(--dim); line-height: 1.55; margin: 0 0 18px; max-width: 62ch; }
  .group { border-top: 1px solid var(--stroke); margin: 0 calc(var(--gutter, 0px) * -1) 26px; }
  .row { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 50px; padding: 10px var(--gutter, 0px); text-align: left; color: var(--dim); border-bottom: 1px solid var(--stroke); }
  button.row:hover { color: var(--ink); }
  .row .action { max-width: 48%; white-space: normal; height: auto; padding-block: 7px; }
  .row.off { opacity: .55; }
  .txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .txt b { color: var(--ink); font-weight: 510; font-size: 13.5px; }
  .txt small { font-size: 12px; color: var(--dim); line-height: 1.45; }
  .browser { flex: none; object-fit: contain; }
  .badge { flex: none; display: grid; place-items: center; width: 28px; height: 28px; border-radius: 7px; color: #fff; font-weight: 700; font-size: 13px; }
  .problem { color: var(--danger, #e5675d); line-height: 1.5; }
  .retry { margin-bottom: 14px; }
  .col :global(.field) { min-width: 0; width: 100%; background: var(--background); border: 1px solid var(--stroke); border-radius: 6px; padding: 9px 10px; font: inherit; color: var(--ink); }
  .col :global(.field:focus) { border-color: var(--accent); outline: none; }
  .col :global(.action.primary) { background: var(--ink); color: var(--background); }
  .themes { display: grid; grid-template-columns: repeat(auto-fit, minmax(128px, 1fr)); gap: 14px; margin-bottom: 28px; }
  .theme.orien[data-theme] {
    height: auto; padding: 0; border-radius: 10px; text-align: left;
    background: var(--background); color: var(--ink); border: 1px solid var(--stroke);
    overflow: hidden; font-size: 12.5px; font-weight: 540;
  }
  .theme.orien[data-theme]:hover { border-color: var(--accent); }
  .theme:focus-visible, .theme[aria-pressed=true] { outline: 2px solid var(--accent); outline-offset: 2px; }

  .name {
    display: flex; align-items: center; gap: 3px; padding: 0 10px;
    flex-wrap: wrap; min-height: 48px; padding-block: 8px;
  }
  .name :global(svg) { color: var(--accent); }
  .swatches { margin-left: auto; display: flex; }
  .swatches i { width: 10px; height: 10px; border-radius: 50%; margin-left: -2px; background: var(--selected); }
  .swatches i:nth-child(2) { background: var(--secondary); }
  .swatches i:last-child { background: var(--accent); }
  @media (max-width: 810px) {
    .themes { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  .credit { color: var(--dim); font-size: 12px; line-height: 1.5; }
  .link { display: inline; color: var(--accent); }
  @media (max-width: 760px) {
    .split:not(.phone) { grid-template-columns: 56px minmax(0, 1fr); }
    .split:not(.phone) nav span { display: none; }
    .split:not(.phone) nav button { justify-content: center; padding: 0; }
  }
  /* iPhone: one column. The list's rows run edge to edge with hairlines. */
  .phone { grid-template-columns: minmax(0, 1fr); }
  .phone nav { padding: 0; border-right: none; gap: 0; }
  .phone nav button { min-height: 52px; padding: 0 16px; gap: 14px; border-radius: 0; border-bottom: 1px solid var(--stroke); color: var(--ink); font-size: 15.5px; font-weight: 450; }
  .phone nav button :global(svg:first-child) { color: var(--quiet); }
  .phone nav button :global(svg:last-child) { color: var(--dim); }
  .phone nav span { flex: 1; }
  .phone nav button:hover { background: none; }
  .phone nav button:active { background: var(--surface); }
  .phone main { --gutter: 16px; padding-top: 16px; }
  .phone .head { display: none; }
  .phone .row { min-height: 44px; }
  .phone .txt b { font-size: 15.5px; font-weight: 450; }
  .phone .group { margin-bottom: 24px; }
  /* Fields 44 pt tall, as iOS's, and the page's main button full width. */
  .phone .col :global(.field) { min-height: 44px; }
  .phone .themes { gap: 12px; }
  .back { margin-left: -6px; color: var(--ink); }
</style>
