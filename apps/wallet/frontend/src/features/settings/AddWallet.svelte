<script lang="ts">
  import Plus from '@lucide/svelte/icons/plus';
  import Restore from '@lucide/svelte/icons/rotate-ccw';
  import { walletProblem } from '../../services/management.ts';

  let { save, disabled = false, onOpen }: {
    save: (name: string, restore: boolean) => Promise<void>;
    disabled?: boolean;
    onOpen?: (open: boolean) => void;
  } = $props();
  let mode = $state<'create' | 'restore'>();
  let name = $state('');
  let busy = $state(false);
  let issue = $state('');

  function open(value?: typeof mode) {
    mode = value;
    name = issue = '';
    onOpen?.(!!value);
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (disabled || busy || !mode || !name.trim()) return;
    busy = true;
    issue = '';
    try {
      await save(name.trim(), mode === 'restore');
      open();
    } catch (error) {
      issue = walletProblem(error);
    } finally { busy = false; }
  }
</script>

{#if mode}
  <form onsubmit={submit}>
    <label>{mode === 'restore' ? 'Restore wallet' : 'Create wallet'}
      <input aria-label="Wallet name" class="field" autocomplete="off" placeholder="Wallet name" maxlength="24"
        required disabled={busy} bind:value={name}/>
    </label>
    <p>{mode === 'restore'
      ? 'Enter your 24 Orien recovery words in the Mac dialog. This restores the first account.'
      : 'Choose a password and write down your 24 recovery words in the Mac dialogs.'}</p>
    {#if issue}<p role="alert">{issue}</p>{/if}
    <div>
      <button class="action primary" disabled={disabled || busy || !name.trim()}>{busy ? 'Working…' : 'Continue'}</button>
      <button class="action" type="button" disabled={busy} onclick={() => open()}>Cancel</button>
    </div>
  </form>
{:else}
  <div>
    <button class="action" {disabled} onclick={() => open('create')}><Plus size={14}/>Create wallet</button>
    <button class="action" {disabled} onclick={() => open('restore')}><Restore size={14}/>Restore wallet</button>
  </div>
{/if}

<style>
  div { display: flex; flex-wrap: wrap; gap: 8px; }
  form, label { display: grid; gap: 10px; }
  label { font-weight: 530; }
  input { color: var(--ink); font-size: 13px; font-weight: 400; padding: 9px 10px; border: 1px solid var(--stroke); border-radius: 6px; min-width: 0; }
  p { color: var(--dim); line-height: 1.5; font-size: 13px; }
  [role=alert] { color: var(--danger, #e5675d); }
  .primary { color: var(--background); background: var(--ink); }
</style>
