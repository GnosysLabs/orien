<script lang="ts">
  import { portal } from '../../platform.ts';
  import { display } from '../../preferences.svelte.ts';
  import { settingsProblem, type SettingsService } from '../../services/settings.ts';

  const { t } = display();
  let { service, onSignedIn }: { service: SettingsService; onSignedIn: () => void } = $props();
  let email = $state('');
  let code = $state('');
  let name = $state('');
  let step = $state<'email' | 'code' | 'name'>('email');
  let problem = $state('');
  let busy = $state(false);
  const ready = $derived(step === 'email' ? /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email.trim())
    : /^\d{6}$/.test(code) && (step !== 'name' || /^[A-Za-z0-9_]{3,20}$/.test(name.trim())));

  async function submit(event: Event) {
    event.preventDefault();
    if (busy || !ready) return;
    busy = true;
    problem = '';
    try {
      if (step === 'email') {
        await service.request({ kind: 'email', email: email.trim() });
        step = 'code';
      } else {
        const answer = await service.request({ kind: 'sign_in', email: email.trim(), code, name: name.trim() });
        if (answer.needsName) step = 'name';
        else { code = ''; onSignedIn(); }
      }
    } catch (e) {
      problem = e === 'refused' ? t(step === 'name' ? 'Check your code or try a different username.' : 'Check your email and code, then try again.') : t(settingsProblem(e));
    } finally { busy = false; }
  }
</script>

<form onsubmit={submit}>
  <h3>{t('Sign in to Orien Network')}</h3>
  <p>{t("One account for all of Orien Network. Enter your email and type the 6-digit code we send; new here, you'll pick a username too. Signed up on orien.network already? Use the same email.")} {portal ? '' : t('Wallet 1.x and 2.0 share this sign-in.')}</p>
  {#if step === 'email'}
    <label>{t('Email')}<input class="field" type="email" autocomplete="email" maxlength="254" bind:value={email} disabled={busy} required/></label>
  {:else}
    <label>{t('Code from the email')} · {email}
      <input class="field" inputmode="numeric" autocomplete="one-time-code" maxlength="6" bind:value={code} disabled={busy} required/>
    </label>
    {#if step === 'name'}
      <label>{t('New account: pick a username')}
        <input class="field" autocomplete="username" maxlength="20" placeholder={t('3 to 20 letters, numbers or _')} spellcheck="false" bind:value={name} disabled={busy} required/>
      </label>
    {/if}
  {/if}
  {#if problem}<p role="alert">{problem}</p>{/if}
  <div>
    <button class="action primary" disabled={!ready || busy}>{t(busy ? 'Loading…' : step === 'email' ? 'Send me a code' : step === 'name' ? 'Make my account' : 'Sign in')}</button>
    {#if step !== 'email'}
      <button class="action" type="button" disabled={busy} onclick={() => { step = 'email'; code = name = problem = ''; }}>{t('Start over')}</button>
    {/if}
  </div>
</form>

<style>
  form { display: grid; gap: 14px; max-width: 400px; }
  h3, p { margin: 0; }
  p { line-height: 1.5; color: var(--dim); }
  [role=alert] { color: var(--danger, #e5675d); }
  label { display: grid; gap: 6px; }
  div { display: flex; gap: 8px; }
  :global(.phone) form { max-width: none; }
  :global(.phone) div .action { flex: 1; justify-content: center; }
</style>
