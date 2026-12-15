<script lang="ts">
  import Scan from '@lucide/svelte/icons/scan-qr-code';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import { scanImage } from '../home/qr.ts';
  import { onMount } from 'svelte';

  let { network, text = $bindable(), focusAmount }: {
    network: string; text: string; focusAmount: () => void;
  } = $props();
  const { t } = display();
  const id = $props.id();
  let input: HTMLInputElement;
  let picker = $state<HTMLInputElement>();
  let reading = $state(false);
  let error = $state('');
  onMount(() => { if (!navigator.maxTouchPoints) input.focus({ preventScroll: true }); });

  async function read(file?: File) {
    reading = true;
    error = '';
    try {
      const value = file ? await scanImage(file) : await navigator.clipboard.readText();
      if (!value?.trim()) { error = 'Enter a ' + network + ' address.'; return; }
      if (!input.isConnected || text) return;
      text = value.trim();
      focusAmount();
    } catch {
      error = file ? 'Couldn’t read that QR image.' : 'Paste directly into the address field.';
    } finally { reading = false; }
  }
</script>

<label for={id}>{t('To')}</label>
<div class="box">
  <input bind:this={input} {id} placeholder={network + ' address'} autocomplete="off" autocapitalize="off"
    spellcheck="false" bind:value={text} oninput={() => error = ''}
    onkeydown={e => { if (e.key === 'Enter' && text) focusAmount(); }}/>
  {#if text}
    <button class="icon" aria-label={t('Clear')} onclick={() => { text = ''; input.focus(); }}><X size={14}/></button>
  {:else}
    <button class="icon" disabled={reading} onclick={() => read()}>{t('Paste')}</button>
    <button class="icon" disabled={reading} onclick={() => picker?.click()} aria-label={t('Scan a QR code')}><Scan size={16}/></button>
    <input type="file" hidden bind:this={picker} accept="image/png,image/jpeg,image/webp" capture="environment"
      onchange={event => { const file = event.currentTarget.files?.[0]; event.currentTarget.value = ''; if (file) void read(file); }}/>
  {/if}
</div>
{#if error}<p role="alert">{error}</p>{/if}

<style>
  .box { display: flex; align-items: center; margin-top: 7px; border: 1px solid var(--stroke); border-radius: 8px; padding: 4px 4px 4px 11px; }
  .box:focus-within { border-color: var(--accent); }
  input, input:focus-visible { min-width: 0; flex: 1; color: var(--ink); font-size: 13px; outline: none; }
</style>
