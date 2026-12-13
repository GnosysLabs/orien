<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import CopyButton from '../../components/CopyButton.svelte';
  import type { Recipient } from '../../services/payments.ts';

  let { address, book, selected }: {
    address: string; book: Map<string, Recipient>; selected?: Recipient;
  } = $props();
  const { t } = display();
  const person = $derived(book.get(address) ?? (selected?.address === address ? selected : undefined));
</script>

<div class="destination">
  <div>
    <span>{t('To')}</span>
    {#if person && person.name !== address}<strong>{person.name}</strong>{/if}
    <code dir="ltr">{address}</code>
  </div>
  <CopyButton text={address} label={t('Copy address')}/>
</div>

<style>
  .destination { display: flex; align-items: center; justify-content: space-between; gap: 8px; margin: 18px 0 8px; }
  .destination div { min-width: 0; }
  strong { display: block; color: var(--ink); font-weight: 490; margin-top: 4px; }
  code { color: var(--quiet); display: block; margin-top: 5px; word-break: break-all; font: 11.5px/1.6 ui-monospace, Menlo, monospace; user-select: text; -webkit-user-select: text; }
</style>
