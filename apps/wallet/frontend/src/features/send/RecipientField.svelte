<script lang="ts">
  import AddressText from '../activity/AddressText.svelte';
  import { onDestroy, onMount, tick } from 'svelte';
  import Scan from '@lucide/svelte/icons/scan-qr-code';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import type { Snapshot, Unit } from '../../services/wallet.ts';
  import { addressProblem, addressText, isRecipient, recents, sender, suggestions,
    type Payments, type Recipient } from '../../services/payments.ts';
  import { compact } from '../activity/activity.ts';
  import { scanImage } from '../home/qr.ts';
  import { useProfiles } from '../activity/profiles.ts';
  import LookalikeWarning from './LookalikeWarning.svelte';
  import RecipientAvatar from './RecipientAvatar.svelte';

  let { snapshot, payments, book, unit, lastRecipient, text = $bindable(), selected = $bindable(), checked = $bindable(), focusAmount }: {
    unit: Unit; lastRecipient?: string; snapshot: Snapshot; payments: Payments; book: Map<string, Recipient>;
    text: string; selected?: Recipient; checked: string; focusAmount: () => void;
  } = $props();

  const { t } = display();
  const id = $props.id();
  let input = $state<HTMLInputElement>();
  let picker = $state<HTMLInputElement>();
  let error = $state('');
  let reading = $state(false);
  let search = $state('');
  let network = $state.raw<Recipient[]>([]);
  let looking = $state(false);
  const address = $derived(addressText(text, unit));
  const orien = $derived(unit === 'ORN');
  let typing = $state(false);
  const preview = $derived(snapshot.payment?.approval === 'preview');
  const valid = $derived(isRecipient(address, preview, unit));
  // A 43-character prefix can itself decode to a Solana key. Let the
  // user finish typing before replacing their input with the address.
  const chosen = $derived(valid && (orien || !typing || address.length === 44));
  const problem = $derived(addressProblem(address, snapshot, book, unit));
  const profiles = useProfiles();
  const person = $derived(profiles().recipient(address, book, selected));
  const recent = $derived(recents(snapshot, book, unit, lastRecipient));
  const shortcuts = $derived(recent.length ? recent : [...book.values()].filter(p => p.source !== 'official').slice(0, 8));
  const local = $derived(!address || chosen ? [] : suggestions(address, book));
  const term = $derived(address.replace(/^@/, '').toLowerCase());
  const canSearch = $derived(!!payments.search && !chosen && /^[a-z0-9_]{2,20}$/.test(term));
  let version = 0;
  $effect(() => {
    // Only resolve known contacts and recents, never arbitrary typed addresses.
    const visible = chosen ? (person ? [person] : []) : address ? local : shortcuts;
    profiles().lookupPeople(visible.filter(p => !p.source).map(p => p.address));
  });
  onMount(() => {
    if (!navigator.maxTouchPoints) {
      if (chosen) focusAmount();
      else input?.focus({ preventScroll: true });
    }
  });
  onDestroy(() => { ++version; });

  // Only search the network after an explicit request. Never send pasted
  // addresses or partial wallet data to a directory as the user types.
  async function find() {
    if (!canSearch || !payments.search) return;
    const request = ++version;
    looking = true;
    error = '';
    try {
      const result = await payments.search(term, unit);
      if (request !== version) return;
      const unique = new Map<string, Recipient>();
      for (const hit of result) {
        if (isRecipient(hit.address, preview, unit) && hit.address !== sender(snapshot, unit) && !local.some(p => p.address === hit.address)) {
          unique.set(hit.address, { ...hit, source: 'network' });
        }
      }
      network = [...unique.values()];
      search = term;
    } catch { if (request === version) error = 'Couldn’t search Orien Network. Try again.'; }
    finally { if (request === version) looking = false; }
  }

  function reset() {
    ++version;
    typing = false;
    selected = undefined;
    checked = '';
    error = search = '';
    network = [];
    looking = reading = false;
  }

  function choose(place: Recipient) {
    reset();
    selected = place;
    text = place.address;
    focusAmount();
  }

  async function clear() {
    reset();
    text = '';
    await tick();
    input?.focus();
  }

  async function read(file?: File) {
    reset();
    const request = version;
    reading = true;
    try {
      const value = file ? await scanImage(file) : await navigator.clipboard.readText();
      if (request !== version) return;
      const destination = addressText(value ?? '', unit);
      if (!isRecipient(destination, preview, unit)) {
        error = orien ? (file ? 'Choose a QR image containing an Orien address.' : t('Not an Orien address'))
          : file ? 'Choose a QR image containing a Solana address.' : 'Enter a Solana wallet address.';
        return;
      }
      text = destination;
      focusAmount();
    } catch {
      if (request === version) error = file ? 'Couldn’t read that QR image. Choose a PNG, JPEG or WebP.' : 'Paste directly into the address field.';
    } finally { if (request === version) reading = false; }
  }
</script>

{#snippet identity(place: Recipient)}
  <RecipientAvatar person={place}/>
  <span class="identity">
    <strong>{place.name}</strong>
    <small>
      {#if place.source === 'own'}{t('Your wallet')} · {:else if place.source === 'official'}{t('Official')} · {:else if place.source === 'network'}Orien Network · {/if}
      {compact(place.address)}
    </small>
  </span>
{/snippet}

<div class="recipient">
  {#if chosen}
    <span>{t('To')}</span>
    <div class="selected">
      {#if person && person.name !== address}<RecipientAvatar {person} size={32}/>{/if}
      <div>
        {#if person && person.name !== address}<strong>{person.name}{person.source === 'official' ? ' · ' + t('Official') : ''}</strong>{/if}
        <AddressText {address}/>
      </div>
      <button class="icon" onclick={clear} aria-label={t('Clear')} title={t('Clear')}><X size={15}/></button>
    </div>
  {:else}
    <label for={id}>{t('To')}</label>
    <div class="box">
      <input bind:this={input} {id} placeholder={t('Name or address')} autocomplete="off" autocapitalize="off"
        spellcheck="false" bind:value={text} oninput={event => {
          reset();
          typing = event instanceof InputEvent && event.inputType === 'insertText';
        }} onblur={() => typing = false} onkeydown={event => {
          if (event.key === 'Enter' && valid) { typing = false; focusAmount(); }
          else if (event.key === 'Enter' && local.length === 1 && !network.length) choose(local[0]!);
          if (event.key === 'Escape' && text) { event.preventDefault(); void clear(); }
        }}/>
      {#if text}
        <button class="icon" onclick={clear} aria-label={t('Clear')}><X size={14}/></button>
      {:else}
        <button class="icon" disabled={reading} onclick={() => read()}>{t('Paste')}</button>
        <button class="icon" disabled={reading} onclick={() => picker?.click()} title={t('Scan a QR code')} aria-label={t('Scan a QR code')}><Scan size={16}/></button>
        <input type="file" hidden bind:this={picker} accept="image/png,image/jpeg,image/webp" capture="environment" onchange={event => {
          const picker = event.currentTarget;
          const file = picker.files?.[0];
          picker.value = '';
          if (file) void read(file);
        }}/>
      {/if}
    </div>
  {/if}

  {#if reading}<p role="status">{t('Loading…')}</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if chosen}
    {#if problem === 'self'}<p class="error">{t("That is this wallet's own address")}</p>
    {:else if problem === 'reserved'}<p class="error">Network accounts can’t receive payments.</p>
    {:else if problem && typeof problem === 'object'}
      <LookalikeWarning {address} like={problem} bind:checked/>
    {:else if !person}<p class="valid">{t('✓ Valid address')}</p>{/if}
  {:else if address}
    {#each [...local, ...network] as place (place.address)}
      <button class="result" onclick={() => choose(place)} aria-label={place.name + ' · ' + place.address}>{@render identity(place)}</button>
    {/each}
    {#if canSearch && search !== term}
      <button type="button" class="action lookup" disabled={looking} onclick={find}><Search size={14}/>{looking ? t('Loading…') : t('Search') + ' · Orien Network'}</button>
    {/if}
    {#if !valid && !local.length && !network.length && !looking}
      {#if orien && /^[0-9a-f]+$/.test(address) && address.length < 64}
        <p role="status">{64 - address.length} more characters</p>
      {:else if search && search === term}
        <p role="status">{t('No results')}</p>
      {:else if !canSearch}
        <p role="status">{orien ? t('Not an Orien address') : 'Enter a Solana wallet address.'}</p>
      {/if}
    {/if}
  {:else if shortcuts.length}
    <p>{t(recent.length ? 'Recents' : 'Saved')}</p>
    <div class="recent">
      {#each shortcuts as place (place.address)}
        {@const label = place.name === place.address ? profiles().recipient(place.address, book)?.name || compact(place.address) : place.name}
        <button onclick={() => choose(place)} aria-label={label + ' · ' + place.address}>
          <RecipientAvatar person={place}/>
          <span>{label}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .recipient { color: var(--dim); font-size: 12.5px; }
  .box, .selected, .result, .recent, .recent button { display: flex; align-items: center; }
  .box, .selected { margin-top: 7px; border: 1px solid var(--stroke); border-radius: 8px; padding: 4px 4px 4px 11px; }
  .box:focus-within { border-color: var(--accent); }
  input, input:focus-visible { min-width: 0; flex: 1; color: var(--ink); font-size: 13px; outline: none; }
  strong { display: block; color: var(--ink); font-weight: 530; }
  .selected { padding-block: 10px; gap: 9px; }
  .selected strong { margin-bottom: 2px; }
  .selected div { min-width: 0; flex: 1; overflow-wrap: anywhere; }
  .selected button { flex: none; }
  .lookup { margin-top: 9px; max-width: 100%; color: var(--ink); }
  .lookup:focus-visible { border-color: var(--accent); }
  .result { padding: 9px 8px; text-align: left; gap: 9px; border-bottom: 1px solid var(--divider); width: 100%; border-radius: 6px; }
  .identity { min-width: 0; }
  small { display: block; font-size: 11px; margin-top: 2px; }
  p { margin-top: 9px; font-size: 12px; }
  .valid { color: var(--good); }
  .error { color: var(--ink); }
  .recent { overflow-x: auto; padding: 5px 2px; gap: 4px; }
  .recent button { flex: none; max-width: 135px; gap: 6px; padding: 4px 8px 4px 3px; border-radius: 16px; color: var(--quiet); font-size: 12px; }
  .recent button:hover, .result:hover { background: var(--surface); }
  .recent span:last-child { white-space: nowrap; text-overflow: ellipsis; overflow: hidden; }
</style>
