<script lang="ts">
  import { onMount, tick, type Snippet } from 'svelte';
  import type { SessionTypes } from '@walletconnect/types';
  import CreditCard from '@lucide/svelte/icons/credit-card';
  import Plus from '@lucide/svelte/icons/plus';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import FileText from '@lucide/svelte/icons/file-text';
  import Wallet from '@lucide/svelte/icons/wallet';
  import Layers from '@lucide/svelte/icons/layers';
  import Scan from '@lucide/svelte/icons/scan-qr-code';
  import Clipboard from '@lucide/svelte/icons/clipboard';
  import Unlink from '@lucide/svelte/icons/unlink';
  import Check from '@lucide/svelte/icons/check';
  import { sessionChains } from './protocol.ts';
  import ConnectMark from './Mark.svelte';
  import license from './LICENSE.md?raw';
  import { display } from '../../preferences.svelte.ts';
  import { say } from './copy.ts';

  let { menu, banner, walletName, mobile, legacy, visit, sessions, icon, chainName, address, orien, solana, busy, ready,
    wallets = [], switchWallet, switching = false,
    error, note, canPay, proposing, camera, scanCode, uri = $bindable(), submit, disconnect, passwordRequired, verify, retry }: {
    menu?: Snippet; banner?: Snippet<[boolean?, boolean?]>;
    mobile: boolean; legacy: boolean; walletName?: string;
    visit: () => () => void;
    icon: (session: SessionTypes.Struct) => Promise<string | null>;
    sessions: SessionTypes.Struct[]; chainName: (id: string) => string; address: string; orien: string; solana: string;
    wallets?: { address: string; name: string; icon?: string }[]; switchWallet?: (address: string) => void | Promise<void>; switching?: boolean;
    busy: boolean; ready: boolean; error: string; note: string;
    canPay: boolean; proposing: boolean; camera: boolean; scanCode: (payOnly: boolean, image?: File) => void; uri: string; submit: (payOnly: boolean) => void;
    disconnect: (topic: string) => void; passwordRequired: boolean;
    verify: (password: string) => void; retry: () => void;
  } = $props();

  const words = display();
  const { t, format, join, settings } = words;
  onMount(() => visit());
  let adding = $state(false);
  let payOnly = $state(false);
  let pasting = $state(false);
  $effect(() => {
    if (proposing) { adding = pasting = payOnly = false; uri = ''; }
  });
  // A pasted connect link connects, whichever button opened the box.
  const paying = $derived(uri.trim().startsWith('https://pay.walletconnect.com/') || (payOnly && !uri.trim().startsWith('wc:')));
  let password = $state('');
  let file = $state<HTMLInputElement>();
  let input = $state<HTMLInputElement>();
  let expanded = $state('');
  let confirming = $state('');
  let terms: HTMLDetailsElement;
  const date = $derived(new Intl.DateTimeFormat(settings.language, { month: 'short', day: 'numeric', year: 'numeric' }));
  const dots: Record<string, string> = {
    'orien:mainnet': '#85dacf', 'solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp': '#9945ff', 'eip155:1': '#879aff', 'eip155:137': '#a071f2', 'eip155:42161': '#31a6ed', 'eip155:10': '#fd5462',
    'eip155:8453': '#337aff', 'eip155:56': '#efbc34', 'eip155:43114': '#e94a56',
  };
  // The account websites see on each network. A wallet's ORN address is not what most of them use.
  const accounts = $derived(([['Solana', solana, 4], [t('Ethereum networks'), address, 6], ['Orien', orien, 6]] as const).filter(([, account]) => account));
  const short = (account: string, start: number) => account.slice(0, start) + '…' + account.slice(-4);
  const held = $derived(wallets.find(w => w.address === orien)
    ?? (orien ? undefined : [wallets.filter(w => w.name === walletName)].find(same => same.length === 1)?.[0]));
  const owner = $derived(walletName || held?.name || t('Your wallet'));
  let choosing = $state(false);
  let moving = $state(false);
  let problem = $state('');
  let chooser = $state<HTMLButtonElement>();
  async function choose(next: string) {
    choosing = false;
    if (next === orien || !switchWallet) { chooser?.focus(); return; }
    problem = '';
    moving = true;
    try { await switchWallet(next); }
    catch (e) { problem = typeof e === 'string' ? e : 'The wallet changed or locked.'; }
    finally { moving = false; }
  }
  function closeWallets(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !choosing) return;
    // Only the list closes: the app's own Escape would leave this screen.
    event.preventDefault();
    event.stopPropagation();
    choosing = false;
    chooser?.focus();
  }
  function togglePairing() {
    adding = !(adding || uri);
    payOnly = pasting = false;
    uri = '';
  }
  async function paste() {
    pasting = true;
    await tick();
    input?.focus();
  }
  function showTerms() {
    if (terms.open) terms.querySelector('summary')?.scrollIntoView({ block: 'start' });
  }
</script>

{#snippet verifyEvm()}
  <p><b>{t('Addresses locked on this device')}</b><br>{t('Unlock once to show balances, activity and receiving addresses for every network. No funds move.')}</p>
  <form onsubmit={event => { event.preventDefault(); verify(password); password = ''; }}>
    {#if passwordRequired}<input type="password" autocomplete="off" placeholder={t('Wallet password')} aria-label={t('Wallet password')} bind:value={password}/>{/if}
    <button class="wc-add" disabled={busy || (passwordRequired && !password)}>{t('Unlock addresses')}</button>
  </form>
{/snippet}

{#snippet face(icon?: string)}
  <span class="wc-face" aria-hidden="true">{#if icon}{icon}{:else}<Wallet size={16}/>{/if}</span>
{/snippet}

<div class="wc-page" class:mobile class:legacy data-no-i18n>
  {#if !legacy}
    <div class="wc-toolbar" data-tauri-drag-region>
      {@render menu?.()}
      <div class="wc-drag" data-tauri-drag-region></div>
      {@render banner?.()}
    </div>
  {/if}
  <div class="wc-scroll">
    <div class="wc-body">
      <div class="wc-heading">
        <div class="wc-owner">
          {#if !legacy}<h1><ConnectMark size={30}/>WalletConnect</h1>{/if}
          <div class="wc-account">
            {#if wallets.length > 1 && switchWallet}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="wc-switch" onkeydown={closeWallets}>
                <button class="wc-wallet" bind:this={chooser} disabled={moving || switching} aria-busy={moving || switching}
                  aria-label={t('Switch wallets') + ': ' + owner} aria-expanded={choosing} onclick={() => choosing = !choosing}>
                  {@render face(held?.icon)}<bdi>{owner}</bdi><ChevronDown size={16}/>
                </button>
                {#if choosing}
                  <ul class="wc-wallets" aria-label={t('Your wallets')}>
                    {#each wallets as wallet (wallet.address)}
                      <li><button aria-current={wallet.address === held?.address ? 'true' : undefined} onclick={() => choose(wallet.address)}>
                        {@render face(wallet.icon)}<bdi>{wallet.name}</bdi>
                        {#if wallets.some(w => w.address !== wallet.address && w.name === wallet.name)}<code>{short(wallet.address, 6)}</code>{/if}
                        {#if wallet.address === held?.address}<Check size={16}/>{/if}
                      </button></li>
                    {/each}
                  </ul>
                {/if}
              </div>
            {:else}
              <div class="wc-wallet">{@render face(held?.icon)}<bdi>{owner}</bdi></div>
            {/if}
            {#if accounts.length}
              <dl>{#each accounts as [network, account, start]}<div><dt>{network}</dt><dd><code>{short(account, start)}</code></dd></div>{/each}</dl>
            {/if}
          </div>
        </div>
        {#if (address || orien) && ready}
          <div class="wc-launch">
            {#if canPay && !adding && !uri}
              <button disabled={busy} onclick={() => { adding = payOnly = true; }}><CreditCard size={17}/>{t('Pay')}</button>
            {/if}
            <button class="wc-add" disabled={busy} aria-expanded={adding || !!uri} onclick={togglePairing}>
              <Plus size={18}/>{adding || uri ? t('Cancel') : t('Connect app')}
            </button>
          </div>
        {/if}
      </div>

      {#if problem}<p class="wc-alert" role="alert">{say(problem, words)}</p>{/if}
      {#if error}<p class="wc-alert" role="alert">{say(error, words)}</p>{/if}
      {#if note}<p class="wc-note" role="status">{say(note, words)}</p>{/if}
      {#if !ready}
        {#if busy}<p role="status">{t('Connecting…')}</p>
        {:else}<button disabled={busy} onclick={retry}>{t('Retry')}</button>{/if}
      {:else if !address && !orien}
        <h2>{t('Verify your account')}</h2>
        {@render verifyEvm()}
      {:else}
        {#if adding || uri}
          <div class="wc-pair">
            {#if payOnly}<h2>WalletConnect Pay</h2><p>{t('Scan the merchant’s QR code or paste a payment link.')}</p>{/if}
            <input type="file" hidden capture={mobile ? 'environment' : undefined} accept="image/png,image/jpeg,image/webp"
              bind:this={file} onchange={() => {
                if (!file) return; const image = file.files?.[0]; file.value = '';
                if (image) scanCode(payOnly, image);
              }}/>
            <div class="wc-options">
              <button disabled={busy} onclick={() => camera ? scanCode(payOnly) : file?.click()}>
                <Scan size={18}/>{camera || mobile ? t('Scan QR code') : t('Open QR image')}
              </button>
              <button disabled={busy} onclick={paste}><Clipboard size={17}/>{t('Paste link')}</button>
            </div>
            {#if pasting || uri}
              <form onsubmit={event => { event.preventDefault(); submit(payOnly); }}>
                <input type="password" placeholder={payOnly ? t('Paste payment link') : t('Paste wc: link')} aria-label={t('WalletConnect link')} autocomplete="off"
                  autocapitalize="off" spellcheck="false" bind:this={input} bind:value={uri}/>
                <button class="wc-add" disabled={busy || !uri.trim()}>{paying ? t('Review') : t('Connect')}</button>
              </form>
            {/if}
          </div>
        {/if}
        <h2>{t('Connected apps')} <span>{sessions.length}</span></h2>
        {#if !sessions.length}
          <div class="wc-empty">
            <ConnectMark size={35}/>
            <strong>{t('No connected apps')}</strong>
            <p>{t('Use a QR code or a WalletConnect link to connect your first app.')}</p>
          </div>
        {/if}
        {#each sessions as session (session.topic)}
          {@const domain = new URL(session.peer.metadata.url).host}
          {@const name = String(session.peer.metadata.name || '').trim().slice(0,120) || domain}
          {@const chains = sessionChains(session.namespaces)}
          {@const active = expanded === session.topic}
          <article>
            <button class="wc-row" aria-expanded={active} onclick={() => {
              confirming = '';
              expanded = active ? '' : session.topic;
            }}>
              <span class="wc-avatar" aria-hidden="true">
                {Array.from(name)[0]?.toUpperCase()}
                {#await icon(session) then src}
                  {#if src}<img {src} alt="" onerror={event => event.currentTarget.setAttribute('hidden', '')}/>{/if}
                {/await}
              </span>
              <span class="wc-name"><strong><bdi>{name}</bdi></strong><bdi dir="ltr">{domain}</bdi></span>
              <span class="wc-state">{t('Connected')}</span>
              <ChevronDown size={17}/>
            </button>
            <div class="wc-meta">
              <span><Layers size={15}/>{chains.length === 1 ? t('1 network') : format('{0} networks', chains.length)}</span>
              <span>{format('Expires {0}', date.format(session.expiry * 1000))}</span>
            </div>
            {#if active}
              <div class="wc-info">
                <div class="wc-chains">
                  {#each chains as id}
                    <span style:--dot={dots[id]}>{chainName(id)}</span>
                  {/each}
                </div>
                {#if session.namespaces.orien}<small>{t('ORIEN account')}</small><code>{orien}</code>{/if}
                {#if session.namespaces.eip155}<small>{t('EVM account')}</small><code>{address}</code>{/if}
                {#if session.namespaces.solana}<small>{t('Solana account')}</small><code>{solana}</code>{/if}
                {#if confirming === session.topic}
                  <p>{join(format('Disconnect from {0}?', domain), !!session.namespaces.eip155 && t('Existing token approvals will remain active.'))}</p>
                  <div class="wc-options">
                    <button disabled={busy} onclick={() => confirming = ''}>{t('Cancel')}</button>
                    <button class="wc-remove" disabled={busy} onclick={() => {
                      disconnect(session.topic); confirming = '';
                    }}>{t('Disconnect')}</button>
                  </div>
                {:else}
                  <button class="wc-remove" disabled={busy} onclick={() => confirming = session.topic}><Unlink size={16}/>{t('Disconnect')}</button>
                {/if}
              </div>
            {/if}
          </article>
        {/each}
        {#if !address}
          <details>
            <summary><Layers size={16}/>{t('Solana, Ethereum and Pay')}<ChevronDown size={15}/></summary>
            {@render verifyEvm()}
          </details>
        {/if}
      {/if}
      <details bind:this={terms} ontoggle={showTerms}>
        <summary><FileText size={16}/>{t('WalletConnect license')}<ChevronDown size={15}/></summary>
        <small>Portions © 2025 Reown, Inc. All Rights Reserved</small>
        {#each license.trim().split(/\n\s*\n/) as paragraph}
          <p>{#each paragraph.replaceAll('\\.', '.').split('**') as part, i}{#if i % 2}<strong>{part}</strong>{:else}{part}{/if}{/each}</p>
        {/each}
      </details>
    </div>
  </div>
</div>

<style>
  .wc-page {
    color:var(--ink); font:14px/1.45 system-ui,sans-serif; text-align:left;
    display:flex; flex-direction:column; height:100%; min-width:0; overflow-wrap:anywhere;
    --wc-brand:#439cff;
    --wc-fill:color-mix(in srgb, var(--wc-brand) 80%, var(--accent));
    --wc-card:color-mix(in srgb, var(--surface) 92%, var(--panel));
    --wc-chip:color-mix(in srgb, var(--ink) 8%, var(--surface));
  }
  .wc-page * { box-sizing:border-box; }
  .wc-toolbar { display:flex; align-items:center; height:50px; flex:none; padding:0 20px 0 var(--traffic,16px); }
  .wc-drag { flex:1; align-self:stretch; }
  .wc-scroll { margin-left:var(--inset,0px); overflow:auto; overscroll-behavior:contain; flex:1; container-type:inline-size; }
  .wc-body { width:100%; max-width:840px; min-height:100%; margin:0 auto; display:flex; flex-direction:column; padding:8px clamp(16px,5%,46px) 26px; }
  .wc-body > * { flex-shrink:0; }
  .mobile .wc-toolbar { height:auto; min-height:10px; }
  .mobile .wc-body { padding-bottom:calc(96px + env(safe-area-inset-bottom)); }
  .legacy { height:auto; flex:1 0 auto; }
  .legacy .wc-scroll { overflow:visible; }
  .legacy .wc-body { padding:0; }
  .wc-heading, h1, h2, .wc-wallet, button, .wc-meta, .wc-meta span, .wc-chains, .wc-chains span,
  .wc-state, summary { display:flex; align-items:center; gap:9px; }
  .wc-heading { justify-content:space-between; align-items:start; gap:16px; margin:0 0 30px; }
  .wc-owner { min-width:0; flex:1; }
  .wc-page h1 { font:670 25px/1.25 system-ui; margin:0 0 12px; letter-spacing:-.8px; }
  .wc-page h2 { font:620 17px/1.3 system-ui; letter-spacing:-.3px; margin:0 0 14px; }
  .wc-page h2 span { font:550 12px/1.5 system-ui; border-radius:20px; background:var(--wc-chip); padding:2px 8px; color:var(--dim); }
  .wc-page :global(svg) { flex:none; }
  h1 :global(svg), .wc-empty :global(svg), summary :global(svg:first-child) { color:var(--wc-brand); }
  .wc-page code { font:13px/1.5 ui-monospace,monospace; direction:ltr; user-select:text; -webkit-user-select:text; }
  .wc-switch { min-width:0; }
  .wc-wallet { width:fit-content; max-width:100%; font-weight:600; font-size:15px; }
  .wc-page button.wc-wallet { min-height:40px; padding:7px 13px; font-size:15px; }
  .wc-account bdi { min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .wc-face { flex:none; width:20px; display:grid; place-items:center; color:var(--dim); font-size:16px; line-height:1; }
  .wc-wallet[aria-expanded=true] :global(svg:last-child) { transform:rotate(180deg); }
  .wc-wallets {
    list-style:none; margin:8px 0 0; padding:5px; max-width:380px; max-height:min(330px,46vh); overflow-y:auto; overscroll-behavior:contain;
    background:var(--wc-card); border:1px solid var(--stroke); border-radius:15px;
  }
  .wc-page .wc-wallets button { width:100%; min-height:44px; padding:8px 11px; background:transparent; border-radius:10px; justify-content:start; text-align:start; }
  .wc-page .wc-wallets button[aria-current] { background:var(--wc-chip); }
  .wc-wallets bdi { margin-right:auto; }
  .wc-wallets code { flex:none; font-size:12px; color:var(--dim); }
  .wc-account dl { display:grid; gap:4px; margin:12px 0 0; width:fit-content; max-width:100%; font-size:13px; color:var(--dim); }
  .wc-account dl div { display:flex; flex-wrap:wrap; justify-content:space-between; column-gap:18px; }
  .wc-account dd { margin:0; }
  .wc-account dd code { white-space:nowrap; color:var(--ink); }
  .wc-page p { margin:0 0 14px; font-size:14px; line-height:1.5; color:var(--dim); }
  .wc-page small { display:block; font-size:13px; color:var(--dim); margin:10px 0 4px; }
  .wc-page button, summary {
    min-height:43px; padding:10px 15px; font:580 14px/1.35 system-ui; cursor:pointer;
    border:0; border-radius:13px; background:var(--wc-chip); color:var(--ink); justify-content:center;
  }
  .wc-page :is(button,summary,input):focus-visible { outline:2px solid var(--accent); outline-offset:2px; }
  .wc-page button:disabled { opacity:.5; cursor:default; }
  @media(hover:hover) {
    .wc-page button:not(:disabled):hover, summary:hover { box-shadow:inset 0 0 0 1px var(--accent); }
  }
  .wc-page button.wc-add { flex:none; white-space:nowrap; color:#051427; background:var(--wc-fill); }
  .wc-add[aria-expanded=true] :global(svg) { transform:rotate(45deg); }
  .wc-page button.wc-remove, .wc-page .wc-alert { color:var(--bad,#f18d95); background:color-mix(in srgb, currentColor 10%, var(--panel)); }
  .wc-page :is(.wc-alert,.wc-note) { border-radius:12px; padding:12px; }
  .wc-page .wc-note { background:var(--surface); color:var(--ink); }
  .wc-pair { margin:0 0 27px; }
  .wc-launch, .wc-options, form { display:flex; gap:10px; flex-wrap:wrap; }
  .wc-launch { flex:none; }
  .wc-options button { flex:1 0 auto; }
  .wc-pair form { margin-top:10px; }
  .wc-page input:not([hidden]) {
    padding:10px 14px; font:16px system-ui; border-radius:13px; border:1px solid var(--stroke);
    color:var(--ink); background:var(--field,var(--panel)); min-width:0; flex:1 1 120px; min-height:44px;
  }
  article, .wc-empty { background:var(--wc-card); border-radius:17px; border:1px solid var(--stroke); margin-bottom:12px; }
  .wc-empty { text-align:center; padding:30px 18px; }
  .wc-empty :global(svg) { display:block; margin:0 auto; }
  .wc-empty strong { display:block; margin:7px 0 4px; }
  .wc-page .wc-empty p { margin:0 auto; max-width:320px; }
  .wc-page button.wc-row { width:100%; padding:19px; gap:13px; background:transparent; text-align:left; border-radius:16px; color:var(--dim); }
  .wc-avatar img { position:absolute; inset:0; width:100%; height:100%; object-fit:contain; background:var(--surface); }
  .wc-avatar {
    position:relative; overflow:hidden; flex:none; width:45px; height:45px; display:grid; place-items:center; border-radius:14px; font-size:22px; font-weight:650;
    background:color-mix(in srgb,var(--accent) 16%,var(--surface)); color:var(--accent);
  }
  .wc-name { display:grid; gap:3px; flex:1; min-width:0; font:400 13px/1.45 system-ui; }
  .wc-name strong { font-size:16px; font-weight:640; line-height:1.3; color:var(--ink); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
  .wc-state { color:var(--good); font:500 12px system-ui; gap:6px; }
  .wc-state::before, .wc-chains span::before { content:""; width:7px; height:7px; border-radius:50%; background:var(--dot,currentColor); }
  .wc-row[aria-expanded=true] :global(svg), details[open] summary :global(svg:last-child) { transform:rotate(180deg); }
  .wc-meta { margin:0 19px; border-top:1px solid var(--stroke); padding:15px 0; gap:7px; justify-content:space-between; color:var(--dim); flex-wrap:wrap; font-size:13px; }
  .wc-meta span { gap:6px; }
  .wc-info { padding:0 19px 18px; }
  .wc-info code { display:block; margin-bottom:16px; font-size:clamp(11px,3.2cqw,13px); }
  .wc-chains { gap:6px; flex-wrap:wrap; margin:0 0 16px; }
  .wc-chains span { background:var(--wc-chip); border-radius:22px; padding:6px 10px; font-size:12px; gap:6px; }
  details { margin-top:auto; padding-top:24px; }
  summary { background:var(--wc-card); border:1px solid var(--stroke); border-radius:30px; color:var(--dim); font-size:13px; min-height:38px; padding:8px 13px; gap:7px; width:fit-content; scroll-margin-top:20px; }
  summary::-webkit-details-marker { display:none; }
  .wc-page details p { font-size:13px; user-select:text; -webkit-user-select:text; }
  details strong { color:var(--ink); }
  @container (max-width:585px) {
    .wc-heading { flex-direction:column; align-items:stretch; gap:18px; }
    .wc-page .wc-launch button { flex:1 0 auto; }
    h1 { justify-content:center; }
    .wc-page .wc-wallet { margin-inline:auto; }
    .wc-wallets { max-width:none; }
    .wc-account dl { margin-inline:auto; }
    .wc-page h1 { font-size:21px; }
    .wc-page button { min-height:44px; }
    .wc-page button.wc-row { padding:16px 13px; gap:9px; }
    .wc-page .wc-options button { padding-inline:9px; font-size:13px; }
    .wc-avatar { width:39px; height:39px; }
    .wc-meta { margin:0 13px; font-size:12px; }
    .wc-info { padding-inline:13px; }
    summary { margin:auto; min-height:44px; }
  }
  @container (max-width:335px) {
    .wc-state { display:none; }
  }
</style>
