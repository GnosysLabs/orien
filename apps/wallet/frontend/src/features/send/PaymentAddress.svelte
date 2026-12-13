<script lang="ts">
  import AddressText from '../activity/AddressText.svelte';
  import { display } from '../../preferences.svelte.ts';
  import CopyButton from '../../components/CopyButton.svelte';
  import type { Recipient } from '../../services/payments.ts';
  import { useProfiles } from '../activity/profiles.ts';
  import RecipientAvatar from './RecipientAvatar.svelte';

  let { address, book, selected }: {
    address: string; book: Map<string, Recipient>; selected?: Recipient;
  } = $props();
  const { t } = display();
  const profiles = useProfiles();
  const person = $derived(profiles().recipient(address, book, selected));
  $effect(() => {
    // Resolve pasted addresses only once the user opens Review.
    if (!person?.source) profiles().lookupPeople([address]);
  });
</script>

<div class="destination">
  <span>{t('To')}</span>
  <div class="who">
    {#if person && person.name !== address}<RecipientAvatar {person} size={36}/>{/if}
    <div>
      {#if person && person.name !== address}<strong>{person.name}</strong>{/if}
      <AddressText {address}/>
    </div>
    <CopyButton text={address} label={t('Copy address')}/>
  </div>
</div>

<style>
  .destination { margin: 18px 0 8px; }
  .who { display: flex; align-items: center; gap: 10px; margin-top: 6px; }
  .who div { min-width: 0; flex: 1; }
  strong { display: block; color: var(--ink); font-size: 14px; font-weight: 550; margin-bottom: 2px; overflow-wrap: anywhere; }
</style>
