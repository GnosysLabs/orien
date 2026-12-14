<script lang="ts">
  import { tick } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { useProfiles } from '../activity/profiles.ts';
  import type { Payments, SavedContact } from '../../services/payments.ts';

  let { owner, address, payments, known, refreshWallet, saving = $bindable(false) }: {
    owner: string; address: string; payments: Payments; known: boolean;
    refreshWallet: () => Promise<void> | undefined; saving?: boolean;
  } = $props();
  const { t, format } = display();
  const profiles = useProfiles();
  const id = $props.id();
  let field = $state<HTMLInputElement>();
  let editing = $state(false);
  let name = $state('');
  let saved = $state.raw<SavedContact>();
  let issue = $state('');
  // Someone with an Orien Network profile is saved as themselves: their
  // profile's name, with all their wallets. Nothing to type.
  const member = $derived(!!profiles().profile(address)?.id);
  const checking = $derived(!profiles().looked(address));

  $effect(() => { if (!known) profiles().lookupPeople([address]); });

  async function save() {
    if (saving || known || (!member && !name.trim())) return;
    issue = '';
    saving = true;
    try {
      saved = await payments.save(owner, address, member ? undefined : name.trim());
      await refreshWallet();
    } catch (error) {
      issue = typeof error === 'string' ? error : 'Could not save contact.';
    } finally { saving = false; }
  }

  async function start() {
    if (member) return save();
    editing = true;
    await tick();
    field?.focus();
  }
</script>

{#if saved}
  <p role="status">{t('Saved')} · {saved.name}{#if saved.person && saved.wallets > 1}{' · ' + format('{0} wallets', saved.wallets)}{/if}</p>
{:else if !known}
  {#if editing && !member}
    <label for={id}>{t('Save as contact')}</label>
    <div>
      <input {id} bind:this={field} placeholder={t('Name')} bind:value={name} maxlength="40" disabled={saving}
        onkeydown={e => { if (e.key === 'Enter' && !e.isComposing) void save(); }}/>
      <button class="icon" disabled={saving || !name.trim()} onclick={save}>{saving ? t('Loading…') : t('Save')}</button>
    </div>
  {:else}
    <button class="action" disabled={saving || checking} onclick={start}>
      {saving || checking ? t('Loading…') : member ? t('Add to contacts') : t('Save as contact')}
    </button>
    {#if member}<p class="note">{t('From their Orien Network profile, with all their wallets.')}</p>{/if}
  {/if}
{/if}
{#if issue}<p role="alert">{issue}</p>{/if}

<style>
  .action { width: 100%; margin-top: 12px; min-height: 36px; color: var(--ink); }
  label { display: block; margin: 17px 0 7px; }
  div { display: flex; align-items: center; gap: 8px; border: 1px solid var(--stroke); border-radius: 8px; padding: 4px 5px 4px 11px; min-height: 41px; }
  div:focus-within { border-color: var(--accent); }
  input { min-width: 0; flex: 1; outline: none; color: var(--ink); }
  p { margin-top: 9px; line-height: 1.55; }
  .note { margin-top: 7px; font-size: 12px; color: var(--dim); }
  p[role=alert] { color: var(--ink); border-left: 2px solid var(--accent); padding-left: 9px; }
</style>
