<script lang="ts">
  import { tick } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Payments } from '../../services/payments.ts';

  let { owner, address, payments, known, refreshWallet, saving = $bindable(false) }: {
    owner: string; address: string; payments: Payments; known: boolean;
    refreshWallet: () => Promise<void> | undefined; saving?: boolean;
  } = $props();
  const { t } = display();
  const id = $props.id();
  let field = $state<HTMLInputElement>();
  let editing = $state(false);
  let name = $state('');
  let saved = $state('');
  let issue = $state('');

  async function save() {
    if (saving || known || !name.trim()) return;
    issue = '';
    saving = true;
    try {
      await payments.save(owner, address, name.trim());
      saved = name.trim();
      await refreshWallet();
    } catch (error) { issue = typeof error === 'string' ? error : 'Could not save contact.'; }
    finally { saving = false; }
  }
</script>

{#if saved}
  <p role="status">{t('Saved')} · {saved}</p>
{:else if !known}
  {#if editing}
    <label for={id}>{t('Save as contact')}</label>
    <div>
      <input {id} bind:this={field} placeholder={t('Name')} bind:value={name} maxlength="40" disabled={saving}
        onkeydown={e => { if (e.key === 'Enter' && !e.isComposing) void save(); }}/>
      <button class="icon" disabled={saving || !name.trim()} onclick={save}>{saving ? t('Loading…') : t('Save')}</button>
    </div>
  {:else}
    <button class="action" onclick={async () => { editing = true; await tick(); field?.focus(); }}>{t('Save as contact')}</button>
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
  p[role=alert] { color: var(--ink); border-left: 2px solid var(--accent); padding-left: 9px; }
</style>
