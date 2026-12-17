<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { onDestroy } from 'svelte';
  import { renderSVG } from 'uqr';
  import MonitorSmartphone from '@lucide/svelte/icons/monitor-smartphone';
  import Plus from '@lucide/svelte/icons/plus';
  import Restore from '@lucide/svelte/icons/rotate-ccw';
  import { walletProblem, type ReceiveWallets, type Invitation } from '../../services/management.ts';

  const { t } = display();
  let { save, receive, disabled = false, onOpen, first = false }: {
    first?: boolean;
    receive?: ReceiveWallets;
    save: (name: string, restore: false | { account: number }) => Promise<void>;
    disabled?: boolean;
    onOpen?: (open: boolean) => void;
  } = $props();
  let mode = $state<'create' | 'restore' | 'receive'>();
  let step = $state.raw<Invitation>();
  let request: AbortController | undefined;
  onDestroy(() => request?.abort());

  async function invite() {
    if (!receive || disabled) return;
    open('receive');
    const controller = request = new AbortController();
    try {
      await receive(next => { step = next; }, controller.signal);
    } catch (error) {
      if (controller.signal.aborted) return;
      step = undefined;
      issue = walletProblem(error, t);
    }
  }
  let name = $state('');
  let account = $state('1');
  const validAccount = $derived(/^[1-9][0-9]{0,9}$/.test(account) && Number(account) <= 4294967295);
  let busy = $state(false);
  let issue = $state('');

  function open(value?: typeof mode) {
    request?.abort();
    request = undefined;
    step = undefined;
    mode = value;
    account = '1';
    name = issue = '';
    onOpen?.(!!value);
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (disabled || busy || !mode || !name.trim() || (mode === 'restore' && !validAccount)) return;
    busy = true;
    issue = '';
    try {
      await save(name.trim(), mode === 'restore' ? { account: Number(account) } : false);
      open();
    } catch (error) {
      issue = walletProblem(error, t);
    } finally { busy = false; }
  }
</script>

{#if mode === 'receive'}
  <section class="invite">
    <h3>{t('Use my other device')}</h3>
    {#if step && 'code' in step}
      {@const qr = renderSVG('orien-link:' + step.code, { ecc: 'Q', border: 4 })}
      <img width="168" height="168" src={'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(qr)} alt={t('Pairing code')}/>
      <code dir="ltr">{step.code}</code>
      <p>{t('On your other device, open Orien Wallet, go to')} <b>{t('Settings')}</b> {t('and choose')} <b>{t('Link a new device')}</b>{t('. Then scan this code, or type it.')}</p>
      <p role="status">{t('Waiting for your other device')}</p>
    {:else if step && 'emoji' in step}
      <strong dir="ltr">{step.emoji}</strong>
      <p>{t('Only send if you see the same three emoji, in the same order.')}</p>
      <p role="status">{t('Waiting for your wallets')}</p>
    {:else if issue}
      <p role="alert">{issue}</p>
      <button class="action primary" onclick={invite}>{t('Try again')}</button>
    {:else}
      <p role="status">{t('Connecting')}</p>
    {/if}
    <button class="action" onclick={() => open()}>{t('Cancel')}</button>
  </section>
{:else if mode}
  <form class:first onsubmit={submit}>
    <label>{t(mode === 'restore' ? 'Restore wallet' : 'Create wallet')}
      <input aria-label={t('Wallet name')} class="field" autocomplete="off" placeholder={t('Wallet name')} maxlength="24"
        required disabled={busy} bind:value={name}/>
    </label>
    {#if mode === 'restore'}
      <label>{t('Account number')}
        <input class="field" inputmode="numeric" autocomplete="off" required disabled={busy}
          aria-invalid={!validAccount} bind:value={account}/>
      </label>
      <p>{t('Use 1 unless your backup lists another account. Each number restores a different wallet. Enter your 24 words when prompted.')}</p>
      {#if !validAccount}<p role="alert">{t('Enter a whole number from 1 to 4294967295.')}</p>{/if}
    {:else}
      <p>{t('Choose a wallet password, then write down your 24 recovery words.')}</p>
    {/if}
    {#if issue}<p role="alert">{issue}</p>{/if}
    <div>
      <button class="action primary" disabled={disabled || busy || !name.trim() || (mode === 'restore' && !validAccount)}>{busy ? t('Loading…') : t('Continue')}</button>
      <button class="action" type="button" disabled={busy} onclick={() => open()}>{t('Cancel')}</button>
    </div>
  </form>
{:else}
  <div class:first>
    <button class="action" class:primary={first} {disabled} onclick={() => open('create')}><Plus size={first ? 16 : 14}/>{t('Create wallet')}</button>
    {#if receive}
      <button class="action" {disabled} onclick={invite}><MonitorSmartphone size={first ? 16 : 14}/>{t('Use my other device')}</button>
    {/if}
    <button class="action" {disabled} onclick={() => open('restore')}><Restore size={first ? 16 : 14}/>{t('Restore wallet')}</button>
  </div>
{/if}

<style>
  .invite { display: grid; gap: 12px; justify-items: center; text-align: center; max-width: 360px; margin: auto; }
  .invite img { border-radius: 10px; background: white; }
  .invite code { font-size: 18px; user-select: text; -webkit-user-select: text; overflow-wrap: anywhere; }
  .invite strong { font-size: 34px; }
  .invite b { color: var(--ink); }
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
