<script lang="ts">
  import { onDestroy } from 'svelte';
  import { renderSVG } from 'uqr';
  import Check from '@lucide/svelte/icons/check';
  import Copy from '@lucide/svelte/icons/copy';
  import Wallet from '@lucide/svelte/icons/wallet';
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Unit } from '../../services/wallet.ts';
  import { assets } from './panels.ts';

  let { unit, name, address }: {
    unit: Unit; name: string; address?: string | null;
  } = $props();
  const { t } = display();
  const network = $derived(unit === 'ORN' ? 'ORN' : 'SOL');
  const sample = $derived(import.meta.env.MODE !== 'desktop' && address?.startsWith('sample-'));
  const destination = $derived(address && (sample || (unit === 'ORN'
    ? /^[a-f0-9]{64}$/.test(address)
    : /^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test(address))) ? address : null);

  // Keep the QR, selectable text and clipboard on one exact, unformatted string.
  const qr = $derived.by(() => {
    if (!destination) return null;
    let modules = 0;
    const svg = renderSVG(destination, { ecc: 'Q', border: 4, onEncoded: result => modules = result.size });
    return {
      src: 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg),
      size: modules * Math.floor(214 / modules),
    };
  });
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

<div class="line"><span>{t('Your wallet')}</span><strong><Wallet size={15}/>{name}</strong></div>
<div class="line"><span>{t('Network')}</span><strong><Mark unit={network}/>{assets[network]}</strong></div>
{#if destination && qr}
  <div class="address">
    <img src={qr.src} alt={t('Your address') + ' · ' + assets[network]} width={qr.size} height={qr.size}/>
    <code bind:this={text} dir="ltr">{destination}</code>
  </div>
  <button class="action" onclick={copy}>
    {#if copied}<Check size={15}/>{:else}<Copy size={15}/>{/if}
    <span aria-live="polite">{copied ? t('Copied') : t('Copy address')}{manual ? (navigator.platform.includes('Mac') ? ' (⌘C)' : ' (Ctrl+C)') : ''}</span>
  </button>
  {#if sample}
    <p>Sample address for preview only.</p>
  {:else if network === 'SOL'}
    <p>{t('Send only SOL or USDC on Solana to this address.')}</p>
  {/if}
{:else}
  <div class="empty">
    <Mark unit={network} size={25}/>
    <p>{network === 'SOL' ? 'No public Solana address is saved for this wallet. Open Solana in Orien Wallet 1.x, then refresh here.' : t('Not available')}</p>
  </div>
{/if}

<style>
  .line, strong { display: flex; align-items: center; gap: 7px; }
  .line { justify-content: space-between; font-size: 12.75px; color: var(--dim); min-height: 32px; }
  .line span { flex: none; }
  strong { font-weight: 480; color: var(--ink); text-align: right; }
  .address { border-top: 1px solid var(--stroke); margin-top: 14px; padding: 24px 0 18px; display: grid; justify-items: center; gap: 18px; }
  img { background: white; border-radius: 9px; max-width: 100%; height: auto; }
  code { font: 12.25px/1.7 ui-monospace, Menlo, monospace; color: var(--quiet); letter-spacing: 0; width: min(32ch, 100%); word-break: break-all; text-align: center; user-select: all; -webkit-user-select: all; }
  button { width: 100%; min-height: 36px; background: var(--ink); color: var(--background); font-weight: 545; }
  button.action:enabled:hover { background: var(--quiet); color: var(--background); }
  p { margin: 13px auto 20px; text-align: center; color: var(--dim); font-size: 12.5px; line-height: 1.5; }
</style>
