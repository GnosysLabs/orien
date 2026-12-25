<script lang="ts">
  import type { Label } from '../../labels.ts';
  import { phone } from '../../platform.ts';
  import { display } from '../../preferences.svelte.ts';
  import { onDestroy } from 'svelte';
  import { settingsProblem, type Pairing, type SettingsService } from '../../services/settings.ts';

  const { t } = display();
  let { service }: { service: SettingsService } = $props();
  let code = $state('');
  let pair = $state.raw<Pairing>();
  let busy = $state(false);
  let sent = $state(0);
  let problem = $state('');
  let expired = $state(false);
  let timeout: ReturnType<typeof setTimeout> | undefined;
  let disposed = false;
  const ready = $derived(pair ? !expired : /^\d{1,5}[-\s]+[a-z]+[-\s]+[a-z]+$/i.test(code.trim()));

  function reset() {
    clearTimeout(timeout);
    if (pair || busy) void service.request({ kind: 'pair_cancel' }).catch(() => {});
    pair = undefined;
    problem = code = ''; expired = false; sent = 0;
  }
  onDestroy(() => { disposed = true; reset(); });

  async function submit(event: Event) {
    event.preventDefault();
    if (!ready || busy) return;
    busy = true; problem = '';
    try {
      if (!pair) {
        const answer = await service.request({ kind: 'pair', code: code.trim() });
        if (disposed) return;
        pair = answer; code = '';
        timeout = setTimeout(() => {
          if (busy) return;
          reset(); problem = t(settingsProblem('expired'));
        }, 180_000);
      } else {
        const result = await service.request({ kind: 'pair_send', token: pair.token });
        if (disposed || !pair) return;
        clearTimeout(timeout); sent = result.count; pair = undefined;
      }
    } catch (e) {
      problem = t(settingsProblem(e));
      if (pair && e !== 'cancelled' && e !== 'busy' && e !== 'wrong-password') expired = true;
    } finally { busy = false; }
  }
</script>

{#if sent}
  <div class="sent">
    <h3 role="status">{t('Sent')} · {sent}</h3>
    <p>{phone ? t('Finish setup on your new device. The originals remain on this iPhone.' as Label) : t('Finish setup on your new device. The originals remain on this computer.')}</p>
    <button class="action" onclick={reset}>{t('Done')}</button>
  </div>
{:else}
  <form onsubmit={submit}>
    {#if !pair}
      {@const [before, after] = t('On your new device, open Orien Wallet and choose {0}. Enter the code shown there. Only use a code from a device you own.').split('{0}')}
      <p>{before}<b>{t('Use my other device')}</b>{after}</p>
      <label>{t('Pairing code')}
        <input class="field" maxlength="96" placeholder="7-orbit-lantern" autocomplete="off" spellcheck="false" autocapitalize="off" disabled={busy} bind:value={code}/>
      </label>
    {:else}
      <p>{t('Only send if you see the same three emoji, in the same order.')}</p>
      <div class="emoji">{pair.emoji}</div>
      <p>{t('Anyone with access to that device can spend from these wallets. They’ll be copied over an encrypted connection. Wallets without recovery words will be skipped.')}</p>
      <ul>
        {#each pair.wallets as wallet}
          <li><b>{wallet.name}</b> <code>{wallet.address.slice(0, 8)}…{wallet.address.slice(-6)}</code>
          </li>
        {/each}
      </ul>
    {/if}
    {#if problem}<p role="alert">{problem}</p>{/if}
    <div class="buttons">
      {#if !expired}
        <button class="action primary" disabled={!ready || busy}>{t(busy ? pair ? 'Confirming…' : 'Connecting' : pair ? 'Emoji match · Send wallets' : 'Connect')}</button>
      {/if}
      {#if pair}<button class="action" type="button" onclick={reset} disabled={busy}>{t(expired ? 'Start over' : 'Cancel')}</button>{/if}
    </div>
  </form>
{/if}

<style>
  form, .sent { display: grid; gap: 18px; max-width: 54ch; }
  .sent { justify-items: start; }
  .sent h3 { margin: 0; }
  .sent p { margin: -12px 0 0; }
  p, li { line-height: 1.6; color: var(--dim); }
  form p, ul { margin: 0; padding: 0; }
  li { display: flex; gap: 10px; flex-wrap: wrap; align-items: center; padding: 8px 0; border-bottom: 1px solid var(--stroke); }
  .emoji { letter-spacing: 6px; font-size: 34px; }
  [role=alert] { color: var(--danger, #e5675d); }
  b { color: var(--ink); font-weight: 560; }
  label { display: grid; gap: 6px; }
  .buttons { display: flex; flex-wrap: wrap; gap: 8px; }
  :global(.phone) .buttons .action { flex: 1 1 100%; justify-content: center; }
  :global(.phone) .emoji { text-align: center; }
</style>
