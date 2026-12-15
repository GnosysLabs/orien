<script lang="ts">
  import type { ActivityProfiles } from '../activity/profiles.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Name from '../looks/Name.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import { onMount, tick } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import Plus from '@lucide/svelte/icons/plus';
  import { addressText, isRecipient, isSolanaAddress, people, personOf, refreshPeople,
    type Payments } from '../../services/payments.ts';
  import Message from '@lucide/svelte/icons/message-circle';
  import { useMessages } from '../messages/mailbox.svelte.ts';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import CopyButton from '../../components/CopyButton.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Snapshot, Unit } from '../../services/wallet.ts';
  import { compact, includesAddress } from '../activity/activity.ts';
  import { phone } from '../../platform.ts';
  import Copy from '@lucide/svelte/icons/copy';
  import Check from '@lucide/svelte/icons/check';
  import History from '@lucide/svelte/icons/history';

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
  let addressField = $state<HTMLTextAreaElement>();
  const network = $derived(unit === 'ORN' ? 'Orien' : 'Solana');
  const address = $derived(unit === 'ORN' ? addressText(input) : input.trim());
  const preview = $derived(snapshot.payment?.approval === 'preview');
  const valid = $derived(unit === 'ORN' ? isRecipient(address, preview) : isSolanaAddress(address, preview));
  // A whole address with an Orien Network profile is saved as that person,
  // by their profile: no name to choose.
  const found = $derived(valid ? profiles.profile(address) : undefined);
  const member = $derived(!!found?.id);
  const checking = $derived(valid && !profiles.looked(address));
  $effect(() => { if (adding && valid) profiles.lookupPeople([address]); });

  onMount(() => {
    if (!settings.hidden) void refreshPeople(payments, snapshot.overview.address, refreshWallet);
  });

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
    (input ? nameField : addressField)?.focus();
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!payments || saving || checking) return;
    if (!valid) {
      issue = format('Enter a valid {0} address.', network);
      return;
    }
    if (address === snapshot.overview.address || address === snapshot.solanaAddress) {
      issue = t("That is this wallet's own address");
      return;
    }
    const known = personOf(snapshot, address)?.name ?? contacts[address];
    if (known) { issue = format('Already saved as {0}.', known); return; }
    saving = true;
    issue = '';
    try {
      await payments.save(snapshot.overview.address, address, member ? undefined : name.trim());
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
  }));

  // Each saved member once, under their profile's name, with all their
  // wallets; then the addresses saved by hand.
  type Entry = { key: string; id?: number; name: string; wallets: { address: string; name: string | null }[] };
  const entries = $derived.by(() => {
    const members = people(snapshot, unit);
    const grouped = new Set(members.flatMap(person => person.wallets.map(wallet => wallet.address)));
    const list: Entry[] = members.map(person => ({
      key: 'member:' + person.id, id: person.id, wallets: person.wallets,
      name: profiles.profile(person.wallets[0]!.address)?.name || person.name,
    }));
    for (const address of saved) {
      if (!grouped.has(address)) list.push({ key: address, name: contacts[address]!, wallets: [{ address, name: null }] });
    }
    return list.sort((a, b) => a.name.localeCompare(b.name, settings.language));
  });

  function matches(entry: Entry) {
    const lower = term.toLowerCase();
    return !term || entry.name.toLowerCase().includes(lower) || entry.wallets.some(wallet =>
      wallet.name?.toLowerCase().includes(lower) || includesAddress(wallet.address, term, unit));
  }
  const book = $derived(entries.filter(matches));
  // A member's look from the Rays shop; an address saved by hand wears one only when it is someone's.
  function worn(address: string, label: string, id?: number) {
    const face = profiles.avatar(address, label);
    if (face.kind || (face.look === null && !id)) return null;
    return lookOf({ id: id ?? face.id, name: face.name }) ?? null;
  }
  const open = new SvelteSet<string>();
  function toggle(key: string) { if (open.has(key)) open.delete(key); else open.add(key); }
  // iPhone: which address was just copied, to show a tick for a moment.
  let copied = $state('');
  let copyTimer: ReturnType<typeof setTimeout>;
  async function copy(address: string) {
    clearTimeout(copyTimer);
    try { await navigator.clipboard.writeText(address); copied = address; } catch { copied = ''; }
    copyTimer = setTimeout(() => copied = '', 1800);
  }
  $effect(() => {
    if (!settings.hidden && !adding) profiles.lookupPeople(book.flatMap(entry => entry.wallets.map(wallet => wallet.address)));
  });
</script>

<!-- Every row has the same columns, as before: Send, Message, Copy. A
     member's row only messages them, and their wallets' rows only send and
     copy, so blanks keep the columns lined up. -->
{#snippet send(address: string, label: string)}
  {#if sendTo}
    <button class="icon" onclick={() => sendTo?.(address)} title={t('Send') + ' ' + unit}
      aria-label={t('Send') + ' ' + unit + ' · ' + label}><ArrowUpRight size={16}/></button>
  {/if}
{/snippet}

{#snippet message(address: string, label: string)}
  {#if messages.enabled()}
    <button class="icon" title={t('Find this address on Orien Network')} aria-label={t('Message') + ' · ' + label}
      onclick={() => messages.open({ address })}><Message size={15}/></button>
  {/if}
{/snippet}

{#snippet contact(entry: Entry)}
  {#if phone}
    {@const first = entry.wallets[0]!.address}
    {@const several = entry.wallets.length > 1}
    {@const expanded = open.has(entry.key) || (several && !!term && !entry.name.toLowerCase().includes(term.toLowerCase()))}
    <div class="row">
      <button class="person" title={several ? undefined : first} aria-expanded={expanded} onclick={() => toggle(entry.key)}
        aria-label={entry.name + (several ? '' : ' ' + first)}>
        <Avatar {...profiles.avatar(first, entry.name)} look={worn(first, entry.name, entry.id)} size={36}/>
        <span class="label">
          <strong class="named"><Name name={entry.name} look={worn(first, entry.name, entry.id)}/></strong>
          {#if several}<small>{format('{0} wallets', entry.wallets.length)}</small>
          {:else}<code dir="ltr">{compact(first)}</code>{/if}
        </span>
        <span class="turn" class:expanded><ChevronDown size={15}/></span>
      </button>
    </div>
    {#if expanded}
      <div class="more">
        {#if several}
          {#each entry.wallets as wallet (wallet.address)}
            <div class="row wallet">
              <button class="person" onclick={() => showParty(wallet.address)} title={wallet.address}
                aria-label={t('Activity') + ' · ' + entry.name + ' · ' + (wallet.name || t('Wallet')) + ' ' + wallet.address}>
                <span class="label">
                  <strong>{wallet.name || t('Wallet')}</strong>
                  <code dir="ltr">{compact(wallet.address)}</code>
                </span>
              </button>
              {@render send(wallet.address, entry.name + ' · ' + (wallet.name || compact(wallet.address)))}
              <button class="icon" aria-label={t('Copy address') + ' · ' + compact(wallet.address)} onclick={() => copy(wallet.address)}>
                {#if copied === wallet.address}<Check size={16}/>{:else}<Copy size={15}/>{/if}
              </button>
            </div>
          {/each}
        {/if}
        <div class="tools">
          {#if !several}
            <button onclick={() => showParty(first)}><History size={17}/>{t('Activity')}</button>
            {#if sendTo}<button onclick={() => sendTo?.(first)}><ArrowUpRight size={17}/>{t('Send')}</button>{/if}
          {/if}
          {#if messages.enabled()}<button onclick={() => messages.open({ address: first })}><Message size={17}/>{t('Message')}</button>{/if}
          {#if !several}
            <button onclick={() => copy(first)}>{#if copied === first}<Check size={17}/>{t('Copied')}{:else}<Copy size={17}/>{t('Copy')}{/if}</button>
          {/if}
        </div>
      </div>
    {/if}
  {:else}
  {@const first = entry.wallets[0]!.address}
  {@const several = entry.wallets.length > 1}
  {@const expanded = several && (open.has(entry.key) || !!term && !entry.name.toLowerCase().includes(term.toLowerCase()))}
  <div class="row">
    <button class="person" title={several ? undefined : first} aria-expanded={several ? expanded : undefined}
      onclick={() => several ? (open.has(entry.key) ? open.delete(entry.key) : open.add(entry.key)) : showParty(first)}
      aria-label={several ? entry.name : t('Activity') + ' · ' + entry.name + ' ' + first}>
      <Avatar {...profiles.avatar(first, entry.name)} look={worn(first, entry.name, entry.id)} size={32}/>
      <span class="label">
        <strong class="named"><Name name={entry.name} look={worn(first, entry.name, entry.id)}/></strong>
        {#if several}<small>{format('{0} wallets', entry.wallets.length)}</small>
        {:else}<code dir="ltr">{compact(first)}</code>{/if}
      </span>
      {#if several}<span class="turn" class:expanded><ChevronDown size={13}/></span>{:else}<ChevronRight size={13}/>{/if}
    </button>
    {#if several}
      {#if sendTo}<span class="slot"></span>{/if}
      {@render message(first, entry.name)}
      <span class="slot"></span>
    {:else}
      {@render send(first, entry.name || compact(first))}
      {@render message(first, entry.name || compact(first))}
      <CopyButton text={first} label={t('Copy address') + ' · ' + compact(first)}/>
    {/if}
  </div>
  {#if expanded}
    {#each entry.wallets as wallet (wallet.address)}
      <div class="row wallet">
        <button class="person" onclick={() => showParty(wallet.address)} title={wallet.address}
          aria-label={t('Activity') + ' · ' + entry.name + ' · ' + (wallet.name || t('Wallet')) + ' ' + wallet.address}>
          <span class="label">
            <strong>{wallet.name || t('Wallet')}</strong>
            <code dir="ltr">{compact(wallet.address)}</code>
          </span>
          <ChevronRight size={13}/>
        </button>
        {@render send(wallet.address, entry.name + ' · ' + (wallet.name || compact(wallet.address)))}
        {#if messages.enabled()}<span class="slot"></span>{/if}
        <CopyButton text={wallet.address} label={t('Copy address') + ' · ' + compact(wallet.address)}/>
      </div>
    {/each}
  {/if}
  {/if}
{/snippet}

{#if adding}
  <form onsubmit={save}>
    <label>{network} {t('Address')}
      <textarea class="field" onkeydown={cancel} bind:this={addressField} bind:value={input} disabled={saving} rows="3" required autocomplete="off" spellcheck="false" autocapitalize="none"></textarea>
    </label>
    {#if member && found}
      <div class="identity" role="status">
        <Avatar {...profiles.avatar(address, found.name)} look={worn(address, found.name ?? '')} size={36}/>
        <span class="label">
          <strong class="named"><Name name={found.name ?? ''} look={worn(address, found.name ?? '')}/></strong>
          <small>{t('From their Orien Network profile, with all their wallets.')}</small>
        </span>
      </div>
    {:else if checking}
      <p class="checking" role="status">{t('Checking Orien Network…')}</p>
    {:else}
      <label>{t('Name')}
        <input class="field" onkeydown={cancel} bind:this={nameField} bind:value={name} disabled={saving} maxlength="40" required autocomplete="off"/>
      </label>
    {/if}
    {#if issue}<p role="alert">{issue}</p>{/if}
    <div class="actions">
      <button type="button" class="action" disabled={saving} onclick={() => adding = false}>{t('Cancel')}</button>
      <button type="submit" class="action primary" disabled={saving || checking || !address || (!member && !name.trim())}>{saving ? t('Loading…') : t('Save')}</button>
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
    {#each book as entry (entry.key)}{@render contact(entry)}{/each}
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
  /* A name from the Rays shop crops itself, so its glow isn't cut. */
  strong.named { overflow: visible; }
  code { font-size: 11.5px; }
  .person:hover { color: var(--ink); }
  small { display: block; font-size: 11.5px; }
  .row > :global(.icon), .slot { flex: none; width: 32px; padding: 0; }
  .turn { display: grid; transition: transform .16s ease; }
  .turn.expanded { transform: rotate(180deg); }
  /* A member's wallets, under them: text lines up with their name. */
  .wallet { background: var(--surface); }
  .wallet .person { padding-left: 41px; min-height: 40px; padding-block: 8px; }
  .wallet strong { font-size: 12.5px; }
  .identity { display: flex; align-items: center; gap: 10px; color: var(--dim); }
  .identity strong { font-size: 14px; }
  .identity small { font-size: 12px; line-height: 1.45; }
  .checking { color: var(--dim); }
  /* iPhone: a plain list. A row shows the name and one line of address;
     tapping it opens its actions underneath. */
  :global(.phone) .actions { gap: 10px; }
  :global(.phone) .actions .field { min-height: 44px; border-radius: 10px; }
  :global(.phone) .add { min-height: 44px; font-size: 13px; border-radius: 10px; }
  :global(.phone) h3 { margin: 22px 0 6px; font-size: 12.5px; }
  :global(.phone) .person { gap: 12px; min-height: 60px; padding: 8px 0; }
  :global(.phone) strong { font-size: 15px; }
  :global(.phone) code, :global(.phone) small { display: block; font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  :global(.phone) .turn { color: var(--dim); }
  :global(.phone) .more { margin-inline: calc(var(--gutter, 0px) * -1); background: var(--surface); border-bottom: 1px solid var(--divider); }
  :global(.phone) .more .row { margin-inline: 0; }
  :global(.phone) .wallet { background: none; }
  :global(.phone) .wallet .person { padding-left: 48px; min-height: 52px; }
  :global(.phone) .wallet > :global(.icon) { width: 44px; }
  :global(.phone) .tools { display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; gap: 8px; padding: 10px var(--gutter, 16px) 12px; }
  :global(.phone) .tools button { display: grid; justify-items: center; gap: 4px; min-height: 56px; padding: 8px 4px; border-radius: 12px; background: var(--selected); color: var(--ink); font-size: 11.5px; font-weight: 500; }
</style>
