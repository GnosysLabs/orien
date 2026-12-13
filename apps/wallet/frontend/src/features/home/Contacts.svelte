<script lang="ts">
  import Message from '@lucide/svelte/icons/message-circle';
  import { useMessages } from '../messages/mailbox.svelte.ts';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import CopyButton from '../../components/CopyButton.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Snapshot, Unit } from '../../services/wallet.ts';
  import { compact, includesAddress, type Row } from '../activity/activity.ts';

  let { contacts = {}, rows, unit, showParty, sendTo }: {
    sendTo?: (address: string) => void;
    contacts?: Snapshot['contacts']; rows: Row[]; unit: Unit; showParty: (address: string) => void;
  } = $props();

  const messages = useMessages();
  const { t, settings } = display();
  let query = $state('');
  const term = $derived(query.trim());
  const recent = $derived([...new Set(rows.filter(r => !['mining', 'fees', 'unstaked'].includes(r.kind)).map(r => r.counterparty).filter((s): s is string => !!s))]);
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
  const others = $derived(recent.filter(a => !contacts[a] && matches(a)));
  let limit = $state(20);
</script>

<div class="field">
  <Search size={14}/>
  <input aria-label={t('Search') + ' · ' + t('Contacts')} placeholder={t('Search')} autocomplete="off"
    spellcheck="false" bind:value={query} oninput={() => limit = 20} onkeydown={event => {
      if (event.key === 'Escape' && query) { event.preventDefault(); query = ''; }
    }}/>
  {#if query}<button class="icon" aria-label={t('Clear')} onclick={() => query = ''}><X size={14}/></button>{/if}
</div>

{#snippet contact(address: string)}
  <div class="row">
    <button class="person" onclick={() => showParty(address)} title={address}
      aria-label={t('Activity') + ' · ' + (contacts[address] || '') + ' ' + address}>
      <span>
        {#if contacts[address]}<strong>{contacts[address]}</strong>{/if}
        <code dir="ltr">{compact(address)}</code>
      </span>
      <ChevronRight size={13}/>
    </button>
    {#if sendTo}
      <button class="icon" onclick={() => sendTo?.(address)} title={t('Send ORN')}
        aria-label={t('Send ORN') + ' · ' + (contacts[address] || compact(address))}><ArrowUpRight size={16}/></button>
    {/if}
    {#if messages.enabled()}
      <button class="icon" title="Find this address on Orien Network"
        aria-label={t('Message') + ' · ' + (contacts[address] || compact(address))}
        onclick={() => messages.open({ address })}><Message size={15}/></button>
    {/if}
    <CopyButton text={address} label={t('Copy address') + ' · ' + compact(address)}/>
  </div>
{/snippet}

{#if book.length}
  <h3>{t('Saved')} <span>{book.length}</span></h3>
  {#each book as address (address)}{@render contact(address)}{/each}
{/if}
{#if others.length}
  <h3>{t('Recents')}</h3>
  {#each others.slice(0, limit) as address (address)}{@render contact(address)}{/each}
  {#if others.length > limit}
    <button class="action more" onclick={() => limit += 20}>{t('Show more')}</button>
  {/if}
{/if}
{#if !book.length && !others.length}<div class="empty">{t('No results')}</div>{/if}

<style>
  .field, .row, .person { display: flex; gap: 9px; align-items: center; color: var(--dim); }
  .field { border: 1px solid var(--stroke); border-radius: 6px; padding: 0 4px 0 10px; min-height: 34px; }
  .field:focus-within { border-color: var(--accent); }
  input, input:focus-visible { min-width: 0; flex: 1; font-size: 13px; color: var(--ink); outline: none; }
  h3 { color: var(--dim); font-size: 12px; font-weight: 500; margin: 20px 0 4px; }
  h3 span { margin-left: 4px; }
  .row { border-bottom: 1px solid var(--divider); }
  .person { flex: 1; min-height: 44px; text-align: left; justify-content: space-between; padding: 10px 0; min-width: 0; }
  strong { display: block; font-size: 13px; font-weight: 490; color: var(--ink); margin-bottom: 3px; }
  code { font-size: 11.5px; }
  .more { display: block; margin: 16px auto; }
  .person:hover { color: var(--ink); }
</style>
