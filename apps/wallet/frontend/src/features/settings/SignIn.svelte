<script lang="ts">
  import { settingsProblem, type SettingsService } from '../../services/settings.ts';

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
      problem = e === 'refused' ? (step === 'name' ? 'Check your code or try a different username.' : 'Check your email and code, then try again.') : settingsProblem(e);
    } finally { busy = false; }
  }
</script>

<form onsubmit={submit}>
  <h3>Sign in to Orien Network</h3>
  <p>Use your email to sign in or create an account. This Mac shares the Network sign-in with Wallet 1.x.</p>
  {#if step === 'email'}
    <label>Email<input class="field" type="email" autocomplete="email" maxlength="254" bind:value={email} disabled={busy} required/></label>
  {:else}
    <label>Six-digit code sent to {email}
      <input class="field" inputmode="numeric" autocomplete="one-time-code" maxlength="6" bind:value={code} disabled={busy} required/>
    </label>
    {#if step === 'name'}
      <label>Choose a username for your new account
        <input class="field" autocomplete="username" maxlength="20" placeholder="3–20 letters, numbers or _" spellcheck="false" bind:value={name} disabled={busy} required/>
      </label>
    {/if}
  {/if}
  {#if problem}<p role="alert">{problem}</p>{/if}
  <div>
    <button class="action primary" disabled={!ready || busy}>{busy ? 'Working…' : step === 'email' ? 'Email me a code' : step === 'name' ? 'Create account' : 'Sign in'}</button>
    {#if step !== 'email'}
      <button class="action" type="button" disabled={busy} onclick={() => { step = 'email'; code = name = problem = ''; }}>Start over</button>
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
</style>
