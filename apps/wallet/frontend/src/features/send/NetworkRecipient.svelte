<script lang="ts">
  import Scan from '@lucide/svelte/icons/scan-qr-code';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import { scanImage } from '../home/qr.ts';
  import { onMount } from 'svelte';

  import Avatar from '../messages/Avatar.svelte';
  import { linkedRecipients, usernameTerm, type Payee, type PortfolioClient, type Holding } from '../../services/portfolio.ts';

  let { row, client, person = $bindable(), text = $bindable(), focusAmount }: {
    row: Holding; client: PortfolioClient; person?: Payee; text: string; focusAmount: () => void;
  } = $props();
  const { t } = display();
  const id = $props.id();
  const network = $derived(row.name);
  const term = $derived(usernameTerm(text));
  let results = $state.raw<Payee[]>([]);
  let looking = $state(false);
  let request = 0;

  function reset() {
    request++;
    results = [];
    person = undefined;
    error = '';
    looking = false;
  }
  async function find() {
    if (!term || looking) return;
    reset();
    const version = request;
    looking = true;
    try {
      const profiles = await client.profiles(term);
      if (request !== version || !input.isConnected) return;
      results = linkedRecipients(profiles, term, row);
      if (!results.length) error = 'No verified ' + network + ' destination found. Enter an address instead.';
    } catch {
      if (request === version) error = 'Couldn’t search Orien Network. Try again.';
    } finally { if (request === version) looking = false; }
  }
  function choose(hit: Payee) {
    reset();
    text = hit.address;
    person = hit;
    focusAmount();
  }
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
      if (!usernameTerm(text)) focusAmount();
    } catch {
      error = file ? 'Couldn’t read that QR image.' : 'Paste directly into the address field.';
    } finally { reading = false; }
  }
</script>

<label for={id}>{t('To')}</label>
<div class="box">
  <input bind:this={input} {id} placeholder={'Name or ' + network + ' address'} autocomplete="off" autocapitalize="off"
    spellcheck="false" bind:value={text} oninput={reset}
    onkeydown={e => { if (e.key === 'Enter' && text) { e.preventDefault(); if (term) void find(); else focusAmount(); } }}/>
  {#if text}
    <button class="icon" aria-label={t('Clear')} onclick={() => { reset(); text = ''; input.focus(); }}><X size={14}/></button>
  {:else}
    <button class="icon" disabled={reading} onclick={() => read()}>{t('Paste')}</button>
    <button class="icon" disabled={reading} onclick={() => picker?.click()} aria-label={t('Scan a QR code')}><Scan size={16}/></button>
    <input type="file" hidden bind:this={picker} accept="image/png,image/jpeg,image/webp" capture="environment"
      onchange={event => { const file = event.currentTarget.files?.[0]; event.currentTarget.value = ''; if (file) void read(file); }}/>
  {/if}
</div>
{#snippet identity(hit: Payee)}
  <Avatar name={hit.name} file={hit.picture} load={client.picture} size={26}/>
  <span><bdi>@{hit.name}</bdi>{#if hit.wallet} · <bdi>{hit.wallet}</bdi>{/if}<code>{hit.address}</code></span>
{/snippet}
{#if person}
  <div class="hit">{@render identity(person)}</div>
{:else if term}
  <button type="button" class="action lookup" disabled={looking} onclick={find}><Search size={14}/>{looking ? t('Loading…') : t('Search') + ' · Orien Network'}</button>
  {#each results as hit}
    <button type="button" class="hit" onclick={() => choose(hit)}>{@render identity(hit)}</button>
  {/each}
{/if}
{#if error}<p role="alert">{error}</p>{/if}

<style>
  .lookup { margin-top: 9px; max-width: 100%; color: var(--ink); }
  .lookup:focus-visible { border-color: var(--accent); }
  .hit { display: flex; gap: 9px; width: 100%; align-items: center; text-align: left; padding: 10px 4px; border-bottom: 1px solid var(--stroke); color: var(--ink); overflow-wrap: anywhere; }
  button.hit:hover { background: var(--selected); }
  code { display: block; font-size: 11px; color: var(--dim); }
  .box { display: flex; align-items: center; margin-top: 7px; border: 1px solid var(--stroke); border-radius: 8px; padding: 4px 4px 4px 11px; }
  .box:focus-within { border-color: var(--accent); }
  input, input:focus-visible { min-width: 0; flex: 1; color: var(--ink); font-size: 13px; outline: none; }
</style>
