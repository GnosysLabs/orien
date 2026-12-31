<script lang="ts">
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import Telescope from '@lucide/svelte/icons/telescope';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import { phone } from '../../platform.ts';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import { loadPage, shortAddress, searchTarget, type Target, type ExplorerRead,
    type CheckpointInfo, type AddressInfo, type Overview, type Top } from '../../services/explorer.ts';
  import type { Directory } from '../../services/staking.ts';
  import type { LastShown } from '../../services/lastShown.ts';
  import { ExplorerNames } from './names.ts';
  import WalletFace, { setPictureLoader } from './WalletFace.svelte';
  import Dashboard from './Dashboard.svelte';
  import Details from './Details.svelte';
  import Loading from '../../components/Loading.svelte';
  import './explorer.css';

  let { menu, banner, read, validators, picture, contacts, exit, sendTo, last }: {
    /** What this page showed last, for its next visit. */
    last?: LastShown;
    validators?: () => Promise<Directory>;
    picture: (file: string) => Promise<string>;
    sendTo?: (address: string) => void;
    menu: Snippet; banner?: Snippet<[boolean?]>; read?: ExplorerRead;
    contacts?: Snapshot['contacts']; exit: () => void;
  } = $props();
  const { t } = display();
  const unavailable: ExplorerRead = async () => { throw 'unavailable'; };
  setPictureLoader(file => picture(file));
  const wallets = new ExplorerNames(query => (read ?? unavailable)(query), () => validators?.());
  const whose = untrack(() => last?.now());
  let overview = $state.raw<Overview | undefined>(untrack(() => last?.get('explorer')));
  let top = $state.raw<Top>();
  let target = $state.raw<Target>();
  let detail = $state.raw<AddressInfo | CheckpointInfo>();
  let stack: Target[] = [];
  let tab = $state<'Checkpoints' | 'Validators' | 'Top wallets'>('Checkpoints');
  let busy = $state(false);
  let failed = $state<'Not available' | "That isn't on the network yet.">();
  let serial = 0;
  let query = $state('');
  let input: HTMLInputElement;
  let invalid = $state(false);
  let focused = $state(false);
  const destination = $derived(searchTarget(query));
  const matches = $derived.by(() => {
    const term = query.trim().toLowerCase().replace(/^@/, '');
    if (!term || destination) return [];
    const names = new Map<string, string>();
    for (const v of overview?.validators ?? []) {
      if (v.account && v.known_as?.toLowerCase().includes(term)) names.set(v.account, v.known_as);
    }
    for (const [address, name] of Object.entries(contacts ?? {})) {
      if (name.toLowerCase().includes(term) && searchTarget(address)?.kind === 'address') names.set(address, name);
    }
    for (const [address, name] of wallets.byAddress) {
      if (names.size >= 8) break;
      if (!names.has(address) && name.text.toLowerCase().includes(term)) names.set(address, name.text);
    }
    return [...names].slice(0, 8);
  });

  export async function refresh() {
    const id = ++serial;
    const get = read ?? unavailable;
    busy = true;
    failed = undefined;
    try {
      if (target) {
        const result = await loadPage(get, target);
        if (id === serial) detail = result;
      } else {
        const result = await loadPage(get, { kind: 'overview' });
        if (id !== serial) return;
        overview = result;
        if (whose) last?.put('explorer', result, whose);
        if (tab === 'Top wallets') await fetchTop(id);
        else top = undefined;
      }
    } catch (error) {
      if (id === serial) failed = error === 'not-found' ? "That isn't on the network yet." : 'Not available';
    } finally {
      if (id === serial) busy = false;
    }
  }

  async function fetchTop(id: number) {
    const result = await loadPage(read ?? unavailable, { kind: 'top' });
    if (id === serial) top = result;
  }

  async function changeTab(next: typeof tab) {
    tab = next;
    if (busy || !overview) return;
    if (next === 'Top wallets' && !top) {
      failed = undefined;
      const id = ++serial;
      busy = true;
      try { await fetchTop(id); }
      catch { if (id === serial) failed = 'Not available'; }
      finally { if (id === serial) busy = false; }
    }
  }

  function clear() {
    query = '';
    invalid = false;
    focused = false;
  }

  export function open(next: Target, remember = true) {
    if (target && remember) stack = [...stack.slice(-19), target];
    clear();
    target = next;
    detail = undefined;
    void refresh();
  }

  export function home() {
    ++serial;
    stack = [];
    clear();
    busy = false;
    failed = undefined;
    target = undefined;
    detail = undefined;
    if (!overview || (tab === 'Top wallets' && !top)) void refresh();
  }

  function back() {
    const previous = stack.pop();
    if (previous) open(previous, false);
    else if (target) home();
    else exit();
  }

  export function keyboard(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      input.focus();
      input.select();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      if (query || invalid) { clear(); input.focus(); }
      else back();
    }
  }

  function search(event: SubmitEvent) {
    event.preventDefault();
    if (destination) open(destination);
    else if (matches.length === 1) open({ kind: 'address', address: matches[0]![0] });
    else { invalid = true; focused = true; input.focus(); return; }
    input.blur();
  }

  onMount(() => {
    void refresh();
    const timer = setInterval(() => {
      if (!target && !busy && document.hasFocus() && !document.hidden) void refresh();
    }, 60_000);
    return () => { ++serial; clearInterval(timer); };
  });
</script>

<div class="xp">
  <header data-tauri-drag-region>
    {@render menu()}
    {#if target}
      <button class="icon back" title={t('Back')} aria-label={t('Back')} onclick={back}>{#if phone}<ChevronLeft size={20}/>{:else}<ArrowLeft size={16}/>{/if}</button>
      <!-- iPhone: Back and the page's name, as a navigation bar; no breadcrumb. -->
      {#if !phone}<button class="root" onclick={home}>{t('Explorer')}</button><ChevronRight size={13}/>{/if}
      <strong title={target.kind === 'address' ? target.address : undefined}>
        {target.kind === 'checkpoint' ? '#' + target.epoch : wallets.get(target.address)?.text ?? shortAddress(target.address)}
      </strong>
    {:else}
      <h1><Telescope size={17}/>{t('Explorer')}</h1>
    {/if}
    <div class="drag" data-tauri-drag-region></div>
    <form role="search" onsubmit={search} onfocusin={() => focused = true}
      onfocusout={event => { if (!event.currentTarget.contains(event.relatedTarget as Node)) focused = false; }}>
      <Search size={14}/>
      <input bind:this={input} bind:value={query} oninput={() => { invalid = false; focused = true; }}
        autocomplete="off" spellcheck="false" autocapitalize="off" aria-label={t('Search')}
        placeholder={t('An address, a name or a checkpoint number')}/>
      {#if query}
        <button type="button" class="icon" aria-label={t('Clear')} onclick={() => { clear(); input.focus(); }}><X size={14}/></button>
      {:else}
        <kbd>{navigator.platform.includes('Mac') ? '⌘' : 'Ctrl'} K</kbd>
      {/if}
      {#if focused && (matches.length || invalid)}
        <div class="results">
          {#each matches as [address, name]}
            <button type="button" onmousedown={e => e.preventDefault()} onclick={() => open({ kind: 'address', address })}>
              <WalletFace {address} name={wallets.get(address)} size={24}/>
              <strong>{name}</strong><code>{shortAddress(address)}</code>
            </button>
          {:else}<p role="status">{t('No results')}</p>{/each}
        </div>
      {/if}
    </form>
    {@render banner?.(busy)}
  </header>
  <main aria-label={t('Explorer')} aria-busy={busy}>
    {#if failed}
      <div class="warning" role="status">{t(failed)} <button class="action" onclick={refresh}>{t('Try again')}</button></div>
    {:else if busy && (target ? !detail : !overview)}
      <div class="empty"><Loading/></div>
    {/if}
    <svelte:boundary>
      {#if overview}
        <div class="sheet" hidden={!!target}>
          <Dashboard {wallets} {overview} {top} {tab} {changeTab} {open} read={read ?? unavailable} {busy}/>
        </div>
      {/if}
      {#if target && detail}
        <div class="sheet">
          {#key target}<Details data={detail} {wallets} {open} {sendTo}/>{/key}
        </div>
      {/if}
      {#snippet failed(_error, reset)}
        <div class="empty">{t('Not available')}
          <button class="action" onclick={async () => { await refresh(); await tick(); reset(); }}>{t('Try again')}</button>
        </div>
      {/snippet}
    </svelte:boundary>
  </main>
</div>

<style>
  .xp { height: 100%; display: grid; grid-template-rows: 50px minmax(0, 1fr); grid-template-columns: minmax(0, 1fr); }
  header, h1, form, .warning { display: flex; align-items: center; gap: 9px; }
  header { border-bottom: 1px solid var(--stroke); padding: 0 20px 0 var(--traffic, 26px); color: var(--dim); }
  h1, strong, .root { font-size: 13px; font-weight: 540; color: var(--ink); }
  header strong { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  header > strong { max-width: 22vw; }
  .root { color: var(--dim); }
  .root:hover { color: var(--ink); }
  .drag { flex: 1; align-self: stretch; }
  form { width: min(37vw, 390px); min-width: 0; padding: 0 8px 0 10px; margin-right: 8px; position: relative;
    min-height: 31px; border: 1px solid var(--stroke); border-radius: 7px; font-size: 12.5px; }
  form:focus-within { border-color: var(--accent); }
  input, input:focus-visible { flex: 1; min-width: 0; outline: none; color: var(--ink); }
  kbd { font: 11px system-ui; white-space: nowrap; }
  :global(.phone) kbd { display: none; }
  .results { position: absolute; top: calc(100% + 5px); left: 0; right: 0; background: var(--panel);
    border: 1px solid var(--stroke); border-radius: 8px; padding: 5px; z-index: 2; box-shadow: 0 10px 18px #0002; }
  .results button, .results p { display: flex; width: 100%; justify-content: space-between; padding: 9px; gap: 8px; }
  .results button { align-items: center; text-align: left; }
  .results strong { flex: 1; }
  .results button:hover { background: var(--selected); border-radius: 4px; }
  main { display: flex; flex-direction: column; min-height: 0; min-width: 0; margin-left: var(--inset, 0px); }
  /* Text keeps the gutter; dividing lines reach both edges. */
  .sheet { overflow: auto; --gutter: clamp(22px, 3vw, 54px); padding: 0 var(--gutter) 32px; }
  .warning { padding: 14px; justify-content: center; font-size: 13px; color: var(--dim); }
  @media (max-width: 940px) { header { gap: 5px; padding-right: 8px; } header > strong { display: none; } }
  :global(.phone) header > strong { display: block; max-width: none; flex: 1; min-width: 0; font-size: 1.0625rem; font-weight: 600; letter-spacing: -.024em; }
  :global(.phone) header > strong + .drag { display: none; }
  :global(.phone) .back { margin-left: -12px; color: var(--ink); }
  :global(.phone) .sheet { --gutter: 16px; padding-bottom: calc(96px + env(safe-area-inset-bottom)); }
  :global(.phone) header { padding-right: 16px; }
  :global(.phone) form { min-height: 36px; margin: 0 0 8px; border-radius: 10px; background: var(--surface); border-color: transparent; }
  :global(.phone) form:focus-within { border-color: var(--accent); }
  :global(.phone) .results { max-height: 50vh; overflow-y: auto; border-radius: 12px; }
  :global(.phone) .results button { min-height: 44px; }
  @media (max-width: 660px) {
    .xp { grid-template-rows: 90px minmax(0, 1fr); }
    header { flex-wrap: wrap; padding-left: 10px; }
    form { order: 1; flex-basis: 100%; }
  }
</style>
