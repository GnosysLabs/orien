<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import Plus from '@lucide/svelte/icons/plus';
  import Restore from '@lucide/svelte/icons/rotate-ccw';
  import { walletProblem } from '../../services/management.ts';

  const { t } = display();
  let { save, disabled = false, onOpen, first = false }: {
    first?: boolean;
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
      issue = walletProblem(error, t);
    } finally { busy = false; }
  }
</script>

{#if mode}
  <form class:first onsubmit={submit}>
    <label>{t(mode === 'restore' ? 'Restore wallet' : 'Create wallet')}
      <input aria-label={t('Wallet name')} class="field" autocomplete="off" placeholder={t('Wallet name')} maxlength="24"
        required disabled={busy} bind:value={name}/>
    </label>
    <p>{mode === 'restore'
      ? t('Enter your 24 Orien recovery words when prompted. This restores the first account.')
      : t('Choose a wallet password, then write down your 24 recovery words.')}</p>
    {#if issue}<p role="alert">{issue}</p>{/if}
    <div>
      <button class="action primary" disabled={disabled || busy || !name.trim()}>{busy ? t('Loading…') : t('Continue')}</button>
      <button class="action" type="button" disabled={busy} onclick={() => open()}>{t('Cancel')}</button>
    </div>
  </form>
{:else}
  <div class:first>
    <button class="action" class:primary={first} {disabled} onclick={() => open('create')}><Plus size={first ? 16 : 14}/>{t('Create wallet')}</button>
    <button class="action" {disabled} onclick={() => open('restore')}><Restore size={first ? 16 : 14}/>{t('Restore wallet')}</button>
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
  div.first { display: grid; width: min(260px, 100%); margin-inline: auto; gap: 10px; }
  .first .action { min-height: 40px; font-size: 13.5px; font-weight: 530; border-radius: 9px; }
  .first .primary { border-color: transparent; }
  .first .primary:enabled:hover { background: var(--quiet); color: var(--background); }
  .first .action:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
  form.first { gap: 14px; }
  form.first input { width: 100%; padding: 11px 12px; border-radius: 9px; background: var(--surface); }
  form.first div { display: grid; grid-template-columns: 1fr 1fr; }
</style>
