<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import Scan from '@lucide/svelte/icons/scan-qr-code';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import { addressProblem, addressText, isRecipient, recents, recipientProfile, suggestions,
    type Payments, type Recipient, type RecipientProfile } from '../../services/payments.ts';
  import { compact } from '../activity/activity.ts';
  import { scanImage } from '../home/qr.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { setupRobots } from '../../services/robots.ts';

  let { snapshot, payments, book, text = $bindable(), selected = $bindable(), focusAmount }: {
    snapshot: Snapshot; payments: Payments; book: Map<string, Recipient>;
    text: string; selected?: Recipient; focusAmount: () => void;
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
  const address = $derived(addressText(text));
  const preview = $derived(snapshot.payment?.approval === 'preview');
  const chosen = $derived(isRecipient(address, preview));
  const problem = $derived(addressProblem(address, snapshot, book));
  const person = $derived(book.get(address) ?? (selected?.address === address ? selected : undefined));
  const recent = $derived(recents(snapshot, book));
  const local = $derived(!address || chosen ? [] : suggestions(address, book));
  const term = $derived(address.replace(/^@/, ''));
  const canSearch = $derived(!!payments.search && !chosen && /^[a-z0-9_]{2,20}$/.test(term));
  let version = 0;
  // Profile pictures for contacts and recents, looked up like 1.x.
  let pictures = $state.raw<Record<string, RecipientProfile | string>>({});
  const asked = new Set<string>();
  $effect(() => {
    const want = [...recent, ...local].map(p => p.address).filter(a => !asked.has(a));
    if (!want.length || !payments.pictures) return;
    want.forEach(a => asked.add(a));
    void payments.pictures(want).then(found => { if (Object.keys(found).length) pictures = { ...pictures, ...found }; }).catch(() => {});
  });
  const pictureOf = (place: Recipient) => place.picture || recipientProfile(pictures[place.address])?.picture;
  const clearAvatars = setupRobots();
  onMount(() => {
    if (!navigator.maxTouchPoints) {
      if (chosen) focusAmount();
      else input?.focus({ preventScroll: true });
    }
  });
  onDestroy(() => { ++version; clearAvatars(); });

  // Only search the network after an explicit request. Never send pasted
  // addresses or partial wallet data to a directory as the user types.
  async function find() {
    if (!canSearch || !payments.search) return;
    const request = ++version;
    looking = true;
    error = '';
    try {
      const result = await payments.search(term);
      if (request !== version) return;
      const unique = new Map<string, Recipient>();
      for (const hit of result) {
        if (isRecipient(hit.address) && hit.address !== snapshot.overview.address && !local.some(p => p.address === hit.address)) {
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
    selected = undefined;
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
      if (!value || !isRecipient(addressText(value), preview)) {
        error = file ? 'Choose a QR image containing an Orien address.' : t('Not an Orien address');
        return;
      }
      text = addressText(value);
      focusAmount();
    } catch {
      if (request === version) error = file ? 'Couldn’t read that QR image. Choose a PNG, JPEG or WebP.' : 'Paste directly into the address field.';
    } finally { if (request === version) reading = false; }
  }
</script>

{#snippet identity(place: Recipient)}
  {#if place.source === 'network' || pictureOf(place)}
    <Avatar name={place.name} file={pictureOf(place)} load={payments.picture} size={24}/>
  {:else}
    <span class="avatar">{place.icon || place.name.slice(0, 1).toUpperCase()}</span>
  {/if}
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
      <div>
        {#if person}<strong>{person.name}{person.source === 'official' ? ' · ' + t('Official') : ''}</strong>{/if}
        <code dir="ltr">{address}</code>
      </div>
      <button class="icon" onclick={clear} aria-label={t('Clear')} title={t('Clear')}><X size={15}/></button>
    </div>
  {:else}
    <label for={id}>{t('To')}</label>
    <div class="box">
      <input bind:this={input} {id} placeholder={t('Name or address')} autocomplete="off" autocapitalize="off"
        spellcheck="false" bind:value={text} oninput={reset} onkeydown={event => {
          if (event.key === 'Enter' && local.length === 1 && !network.length) choose(local[0]!);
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
      <p class="error" role="alert">This looks like {problem.name}’s address but differs in the middle. Check the full address with them.</p>
    {:else if !person}<p class="valid">{t('✓ Valid address')}</p>{/if}
  {:else if address}
    {#each [...local, ...network] as place (place.address)}
      <button class="result" onclick={() => choose(place)} aria-label={place.name + ' · ' + place.address}>{@render identity(place)}</button>
    {/each}
    {#if canSearch && search !== term}
      <button class="lookup" disabled={looking} onclick={find}>{looking ? t('Loading…') : t('Search') + ' · Orien Network'}</button>
    {/if}
    {#if !local.length && !network.length && !looking}
      <p role="status">
        {#if /^[0-9a-f]+$/.test(address) && address.length < 64}{64 - address.length} more characters
        {:else if search === term}{t('No results')}
        {:else}{t('Not an Orien address')}{/if}
      </p>
    {/if}
  {:else if recent.length}
    <p>{t('Recents')}</p>
    <div class="recent">
      {#each recent as place (place.address)}
        <button onclick={() => choose(place)} aria-label={place.name + ' · ' + place.address}>
          {#if pictureOf(place)}<Avatar name={place.name} file={pictureOf(place)} load={payments.picture} size={24}/>
          {:else}<span class="avatar">{place.icon || place.name.slice(0, 1).toUpperCase()}</span>{/if}
          <span>{place.name}</span>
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
  code { display: block; user-select: text; -webkit-user-select: text; word-break: break-all; margin-top: 3px; color: var(--quiet); font: 11.5px/1.6 ui-monospace, Menlo, monospace; }
  .selected { padding-block: 10px; justify-content: space-between; }
  .selected div { min-width: 0; }
  .selected button { flex: none; }
  .lookup { color: var(--accent); padding: 8px 0; }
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
  .avatar { border-radius: 50%; background: var(--selected); color: var(--quiet); display: grid; place-content: center; width: 24px; height: 24px; flex: none; }
</style>
