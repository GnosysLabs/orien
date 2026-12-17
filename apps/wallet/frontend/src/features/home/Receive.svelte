<script lang="ts">
  import { onDestroy } from 'svelte';
  import { renderSVG } from 'uqr';
  import Check from '@lucide/svelte/icons/check';
  import Copy from '@lucide/svelte/icons/copy';
  import Wallet from '@lucide/svelte/icons/wallet';
  import Share from '@lucide/svelte/icons/share';
  import { sharePicture } from './qr.ts';
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Unit } from '../../services/wallet.ts';
  import { networkTabs, type Holding } from '../../services/portfolio.ts';
  import { assets, networkOf } from './panels.ts';

  let { unit, chain, name, icon, address, setup }: {
    setup?: () => Promise<void>;
    unit?: Unit; chain?: Holding; name: string; icon?: string | null; address?: string | null;
  } = $props();
  const { t } = display();
  const network = $derived(chain
    ? chain.chain === -1 ? 'SOL' : networkTabs.find(n => n.id === chain.chain)?.logo
    : unit && networkOf(unit));
  const networkName = $derived(chain?.name ?? (unit ? assets[networkOf(unit)] : ''));
  const currency = $derived(chain?.unit ?? unit);
  const token = $derived(currency === 'USDT' ? 'usdt' : currency === 'USDC' ? 'USDC' : network);
  const sample = $derived(import.meta.env.MODE !== 'desktop' && address?.startsWith('sample-'));
  const destination = $derived.by(() => {
    if (!address || !network) return null;
    if (sample) return address;
    // Only display the formats derived by this wallet for the selected network.
    const pattern = network === 'ORN' ? /^[a-f0-9]{64}$/
      : network === 'SOL' ? /^[1-9A-HJ-NP-Za-km-z]{32,44}$/
      : network === 'bitcoin' ? /^bc1q[a-z0-9]{38}$/
      : /^0x[0-9a-fA-F]{40}$/;
    return pattern.test(address) ? address : null;
  });

  // Keep the QR, selectable text and clipboard on one exact, unformatted string.
  const qr = $derived.by(() => {
    if (!destination) return null;
    let modules = 0;
    try {
      const svg = renderSVG(destination, { ecc: 'Q', border: 4, onEncoded: result => modules = result.size });
      return {
        src: 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg),
        modules, size: modules * Math.floor(214 / modules),
      };
    } catch { return null; }
  });
  const canShare = $derived(typeof navigator.share === 'function');
  let picture = $state.raw<File>();
  let unlocking = $state(false);
  let issue = $state('');
  async function unlock() {
    if (!setup || unlocking) return;
    unlocking = true;
    issue = '';
    try { await setup(); }
    catch (error) { issue = String(error); }
    finally { unlocking = false; }
  }
  let sharing = $state(false);
  let shareError = $state(false);
  let qrFailed = $state(false);
  $effect(() => {
    if (network !== 'ORN' || !canShare || !destination || !qr || !navigator.canShare) return;
    let current = true;
    void sharePicture(destination, qr.src, qr.modules).then(file => {
      if (current) picture = file;
    }).catch(() => { /* Text sharing still works. */ });
    return () => { current = false; };
  });

  async function share() {
    if (!destination || sharing || !canShare) return;
    sharing = true;
    shareError = false;
    try {
      const data: ShareData = { text: destination };
      if (network === 'ORN' && picture && navigator.canShare?.({ ...data, files: [picture] })) data.files = [picture];
      await navigator.share(data);
    } catch (error) {
      shareError = !(error instanceof Error && error.name === 'AbortError');
    } finally { sharing = false; }
  }
  let text = $state<HTMLElement>();
  let copied = $state(false);
  let manual = $state(false);
  let timer: ReturnType<typeof setTimeout>;
  onDestroy(() => clearTimeout(timer));

  async function copy() {
    if (!destination) return;
    clearTimeout(timer);
    try {
      await navigator.clipboard.writeText(destination);
      if (!text?.isConnected) return;
      copied = true;
      manual = false;
      timer = setTimeout(() => copied = false, 1800);
    } catch {
      if (!text?.isConnected) return;
      copied = false;
      manual = true;
      const range = document.createRange();
      range.selectNodeContents(text);
      const selection = window.getSelection();
      selection?.removeAllRanges();
      selection?.addRange(range);
    }
  }
</script>

<div class="line"><span>{t('Your wallet')}</span><strong>{#if icon}<span aria-hidden="true">{icon}</span>{:else}<Wallet size={15}/>{/if}{name}</strong></div>
<div class="line"><span>{t('Network')}</span><strong><Mark unit={network}/>{networkName}</strong></div>
{#if network === 'SOL' || (chain && token !== network)}
  <div class="line"><span>{t('Currency')}</span><strong><Mark unit={token}/>{currency}</strong></div>
{/if}
{#if destination}
  <div class="address">
    {#if qr && !qrFailed}
      <img src={qr.src} alt={t('Your address') + ' · ' + networkName} width={qr.size} height={qr.size} onerror={() => qrFailed = true}/>
    {:else}
      <p role="status">QR code unavailable. Copy the address below.</p>
    {/if}
    <code bind:this={text} dir="ltr">{destination}</code>
  </div>
  {#if canShare}
    <button class="action" onclick={share} disabled={sharing}><Share size={15}/>{t('Share address')}</button>
    {#if shareError}<p role="alert">Couldn’t share the address. Try copying it instead.</p>{/if}
  {/if}
  <button class="action" class:secondary={canShare} onclick={copy}>
    {#if copied}<Check size={15}/>{:else}<Copy size={15}/>{/if}
    <span aria-live="polite">{copied ? t('Copied') : t('Copy address')}{manual ? (navigator.platform.includes('Mac') ? ' (⌘C)' : ' (Ctrl+C)') : ''}</span>
  </button>
  {#if sample}
    <p>Sample address for preview only.</p>
  {:else if network !== 'ORN'}
    <p>Send only {currency} on {networkName} to this address.</p>
  {:else}
    <p>{t('Safe to share: an address can only receive ORN.')}</p>
  {/if}
{:else}
  <div class="empty">
    <Mark unit={network} size={25}/>
    {#if setup}
      <p>Unlock once to verify your receiving addresses on this device.</p>
      <button class="action primary" disabled={unlocking} onclick={unlock}>{unlocking ? t('Loading…') : 'Unlock addresses'}</button>
      {#if issue}<p role="alert">{issue}</p>{/if}
    {:else}
      <p>{t('Not available')}</p>
    {/if}
  </div>
{/if}

<style>
  .line, strong { display: flex; align-items: center; gap: 7px; }
  .line { justify-content: space-between; font-size: 12.75px; color: var(--dim); min-height: 32px; }
  .line span { flex: none; }
  strong { font-weight: 480; color: var(--ink); text-align: right; }
  .address { border-top: 1px solid var(--stroke); margin: 14px calc(var(--gutter, 0px) * -1) 0; padding: 24px var(--gutter, 0px) 18px; display: grid; justify-items: center; gap: 18px; }
  img { background: white; border-radius: 9px; max-width: 100%; height: auto; }
  code { font: 12.25px/1.7 ui-monospace, Menlo, monospace; color: var(--quiet); letter-spacing: 0; width: min(32ch, 100%); word-break: break-all; text-align: center; user-select: all; -webkit-user-select: all; }
  button { width: 100%; min-height: 36px; background: var(--ink); color: var(--background); font-weight: 545; }
  :global(.phone) button { min-height: 46px; border-radius: 10px; font-weight: 600; }
  button.action:enabled:hover { background: var(--quiet); color: var(--background); }
  button.secondary { background: none; color: var(--ink); margin-top: 8px; }
  button.secondary:enabled:hover { background: var(--surface); color: var(--ink); }
  p { margin: 13px auto 20px; text-align: center; color: var(--dim); font-size: 12.5px; line-height: 1.5; }
</style>
