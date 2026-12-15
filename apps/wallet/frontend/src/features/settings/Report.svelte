<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { autoGrow } from '../../components/autoGrow.ts';
  import { settingsProblem, type SettingsService } from '../../services/settings.ts';
  import pkg from '../../../package.json';

  const { t } = display();
  let { service }: { service: SettingsService } = $props();
  const places = [['wallet', 'Wallet'], ['send', 'Send & Receive'], ['mining', 'Mining'], ['community', 'Community'],
    ['messages', 'Messages'], ['explorer', 'Explorer'], ['settings', 'Settings'], ['other', 'Other']] as const;
  let where = $state('');
  let place = $state('');
  let what = $state('');
  let email = $state('');
  let sending = $state(false);
  let sent = $state(false);
  let problem = $state('');
  const ready = $derived(!!where && !!what.trim() && (where !== 'other' || !!place.trim()));

  async function send() {
    if (sending || !ready) return;
    problem = '';
    const mail = email.trim();
    if (mail && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(mail)) { problem = t("That email doesn't look right. Check it, or leave it empty."); return; }
    sending = true;
    try {
      await service.request({ kind: 'report', report: {
        where, what: what.trim(), ...(where === 'other' ? { place: place.trim() } : {}), ...(mail ? { email: mail } : {}),
        app: { version: 'Wallet ' + pkg.version, system: navigator.platform, window: innerWidth + '×' + innerHeight },
      } });
      sent = true;
    } catch (e) { problem = t(settingsProblem(e)); }
    finally { sending = false; }
  }
  function again() { where = place = what = email = problem = ''; sent = false; }
</script>

{#if sent}
  <h3>{t("Thanks, it's sent")}</h3>
  <p class="dim">{email.trim() ? t("We'll look into it, and write to you if we need to know more.") : t("We'll look into it.")}</p>
  <button class="action" onclick={again}>{t('Report something else')}</button>
{:else}
  <p class="dim">{t('Tell us what went wrong. Every report is read.')}</p>
  <fieldset disabled={sending}>
  <span class="label">{t('Where did it happen?')}</span>
  <div class="where">
    {#each places as [id, name]}<button class="action" aria-pressed={where === id} onclick={() => where = id}>{t(name)}</button>{/each}
  </div>
  {#if where === 'other'}<input class="field" maxlength="100" placeholder={t('Where was it?')} bind:value={place}/>{/if}
  <span class="label">{t('What went wrong?')}</span>
  <textarea use:autoGrow={what} class="field" rows="5" maxlength="2000" placeholder={t('Tell us what happened')} bind:value={what}></textarea>
  <span class="label">{t('Your email')} <small>{t('(optional, for a reply)')}</small></span>
  <input class="field" type="email" maxlength="200" placeholder="you@example.com" autocomplete="email" spellcheck="false" bind:value={email}/>
  </fieldset>
  <p class="dim small">{t('Reports include the app version, operating system and window size. Signed-in reports are linked to your account. Never include passwords, recovery words or private keys.')}</p>
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  <button class="action primary" disabled={!ready || sending} onclick={send}>{t(sending ? 'Sending…' : 'Send report')}</button>
{/if}

<style>
  fieldset { border: 0; padding: 0; margin: 0; min-width: 0; }
  h3 { font-size: 15px; font-weight: 560; margin: 0 0 10px; }
  .dim { color: var(--dim); line-height: 1.5; margin: 0 0 14px; }
  .small { font-size: 12px; }
  .label { display: block; margin: 14px 0 8px; font-weight: 520; }
  .label small { color: var(--dim); font-weight: 400; }
  .where { display: flex; flex-wrap: wrap; gap: 7px; }
  .where [aria-pressed=true] { border-color: var(--accent); color: var(--ink); }
  .field { display: block; width: 100%; color: var(--ink); background: var(--background); padding: 8px 10px; border: 1px solid var(--stroke); border-radius: 6px; font: inherit; }
  input.field { margin-top: 8px; }
  .problem { color: var(--danger, #e5675d); }
  :global(.phone) .action.primary { width: 100%; justify-content: center; margin-top: 4px; }
  :global(.phone) .where { gap: 8px; }
  :global(.phone) .small { margin-top: 12px; }
  :global(.phone) .field { border-radius: 10px; padding: 10px 12px; }
</style>
