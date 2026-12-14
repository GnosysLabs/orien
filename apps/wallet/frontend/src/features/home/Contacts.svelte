<script lang="ts">
  import type { ActivityProfiles } from '../activity/profiles.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { tick } from 'svelte';
  import Plus from '@lucide/svelte/icons/plus';
  import { addressText, isRecipient, isSolanaAddress, type Payments } from '../../services/payments.ts';
  import Message from '@lucide/svelte/icons/message-circle';
  import { useMessages } from '../messages/mailbox.svelte.ts';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import CopyButton from '../../components/CopyButton.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Snapshot, Unit } from '../../services/wallet.ts';
  import { compact, includesAddress } from '../activity/activity.ts';

  let { profiles, snapshot, payments, refreshWallet, unit, showParty, sendTo }: {
    profiles: ActivityProfiles;
    sendTo?: (address: string) => void;
    snapshot: Snapshot; payments?: Payments; refreshWallet: () => Promise<void> | undefined;
    unit: Unit; showParty: (address: string) => void;
  } = $props();

  const contacts = $derived(snapshot.contacts ?? {});
  let adding = $state(false);
  let saving = $state(false);
  let name = $state('');
  let input = $state('');
  let issue = $state('');
  let nameField = $state<HTMLInputElement>();
  const network = $derived(unit === 'ORN' ? 'Orien' : 'Solana');
  const address = $derived(unit === 'ORN' ? addressText(input) : input.trim());

  function cancel(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    if (!saving) adding = false;
  }

  async function add() {
    name = query.trim().length < 32 ? query.trim() : '';
    issue = '';
    input = query.trim().length >= 32 ? query : '';
    adding = true;
    await tick();
    nameField?.focus();
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!payments || saving) return;
    const preview = snapshot.payment?.approval === 'preview';
    if (!(unit === 'ORN' ? isRecipient(address, preview) : isSolanaAddress(address, preview))) {
      issue = format('Enter a valid {0} address.', network);
      return;
    }
    if (address === snapshot.overview.address || address === snapshot.solanaAddress) {
      issue = t("That is this wallet's own address");
      return;
    }
    if (contacts[address]) { issue = format('Already saved as {0}.', contacts[address]); return; }
    saving = true;
    issue = '';
    try {
      await payments.save(snapshot.overview.address, address, name.trim());
      query = '';
      await refreshWallet();
      adding = false;
    } catch (error) { issue = String(error); }
    finally { saving = false; }
  }

  const messages = useMessages();
  const { t, format, settings } = display();
  let query = $state('');
  const term = $derived(query.trim());
  const saved = $derived(Object.keys(contacts).filter(address => {
    // The native reader validates both address formats. USDC shares the Solana book.
    const orien = address.length === 64 || (import.meta.env.MODE !== 'desktop' && address.startsWith('sample-orn-'));
    return (unit === 'ORN') === orien;
  }).sort((a, b) => contacts[a]!.localeCompare(contacts[b]!, settings.language)));

  function matches(address: string) {
    return !term || contacts[address]?.toLowerCase().includes(term.toLowerCase())
      || includesAddress(address, term, unit);
  }
  const book = $derived(saved.filter(matches));
  $effect(() => {
    if (!settings.hidden && !adding) profiles.lookupPeople(book);
  });
</script>

{#snippet contact(address: string)}
  <div class="row">
    <button class="person" onclick={() => showParty(address)} title={address}
      aria-label={t('Activity') + ' · ' + (contacts[address] || '') + ' ' + address}>
      <Avatar {...profiles.avatar(address, contacts[address])} size={32}/>
      <span class="label">
        {#if contacts[address]}<strong>{contacts[address]}</strong>{/if}
        <code dir="ltr">{compact(address)}</code>
      </span>
      <ChevronRight size={13}/>
    </button>
    {#if sendTo}
      <button class="icon" onclick={() => sendTo?.(address)} title={t('Send') + ' ' + unit}
        aria-label={t('Send') + ' ' + unit + ' · ' + (contacts[address] || compact(address))}><ArrowUpRight size={16}/></button>
    {/if}
    {#if messages.enabled()}
      <button class="icon" title={t('Find this address on Orien Network')}
        aria-label={t('Message') + ' · ' + (contacts[address] || compact(address))}
        onclick={() => messages.open({ address })}><Message size={15}/></button>
    {/if}
    <CopyButton text={address} label={t('Copy address') + ' · ' + compact(address)}/>
  </div>
{/snippet}

{#if adding}
  <form onsubmit={save}>
    <label>{t('Name')}
      <input class="field" onkeydown={cancel} bind:this={nameField} bind:value={name} disabled={saving} maxlength="40" required autocomplete="off"/>
    </label>
    <label>{network} {t('Address')}
      <textarea class="field" onkeydown={cancel} bind:value={input} disabled={saving} rows="3" required autocomplete="off" spellcheck="false" autocapitalize="none"></textarea>
    </label>
    {#if issue}<p role="alert">{issue}</p>{/if}
    <div class="actions">
      <button type="button" class="action" disabled={saving} onclick={() => adding = false}>{t('Cancel')}</button>
      <button type="submit" class="action primary" disabled={saving || !name.trim() || !address}>{saving ? t('Loading…') : t('Save')}</button>
    </div>
  </form>
{:else}
  <div class="actions">
    <div class="field">
      <Search size={14}/>
      <input aria-label={t('Search') + ' · ' + t('Contacts')} placeholder={t('Search')} autocomplete="off"
        spellcheck="false" bind:value={query} onkeydown={event => {
          if (event.key === 'Escape' && query) { event.preventDefault(); query = ''; }
        }}/>
      {#if query}<button class="icon" aria-label={t('Clear')} onclick={() => query = ''}><X size={14}/></button>{/if}
    </div>
    {#if payments}<button class="action add" onclick={add}><Plus size={14}/>{t('Add contact')}</button>{/if}
  </div>

  {#if book.length}
    <h3>{t('Saved')} <span>{book.length}</span></h3>
    {#each book as address (address)}{@render contact(address)}{/each}
  {/if}
  {#if !book.length}<div class="empty">{t('No results')}</div>{/if}
{/if}

<style>
  .actions { display: flex; align-items: center; gap: 8px; justify-content: flex-end; }
  .actions .field { flex: 1; min-width: 0; }
  .add { font-size: 12px; min-height: 34px; }
  .primary { background: var(--ink); color: var(--background); }
  form { display: grid; gap: 16px; font-size: 12.5px; color: var(--dim); }
  label { display: grid; gap: 6px; }
  form .field { width: 100%; color: var(--ink); padding: 8px 10px; outline: none; }
  textarea { font: 12px/1.5 ui-monospace, monospace; overflow-wrap: anywhere; resize: none; background: transparent; }
  p { color: var(--danger, #ed8181); }
  .field, .row, .person { display: flex; gap: 9px; align-items: center; color: var(--dim); }
  .field { border: 1px solid var(--stroke); border-radius: 6px; padding: 0 4px 0 10px; min-height: 34px; }
  .field:focus-within { border-color: var(--accent); }
  input, input:focus-visible { min-width: 0; flex: 1; font-size: 13px; color: var(--ink); outline: none; }
  h3 { color: var(--dim); font-size: 12px; font-weight: 500; margin: 20px 0 4px; }
  h3 span { margin-left: 4px; }
  .row { border-bottom: 1px solid var(--divider); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  .person { flex: 1; min-height: 44px; text-align: left; justify-content: space-between; padding: 10px 0; min-width: 0; }
  .label { min-width: 0; flex: 1; }
  strong { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; font-weight: 490; color: var(--ink); margin-bottom: 3px; }
  code { font-size: 11.5px; }
  .person:hover { color: var(--ink); }
</style>
