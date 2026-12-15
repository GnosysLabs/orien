<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { useWalletSettings } from './navigation.ts';
  import SignIn from './SignIn.svelte';
  import { onMount } from 'svelte';
  import { settingsProblem, type Referrals, type SettingsService } from '../../services/settings.ts';

  const { t, format, settings } = display();
  let { service, onSignedIn }: { service: SettingsService; onSignedIn?: () => void } = $props();
  const manageWallets = useWalletSettings();
  let signedOut = $state(false);
  let tab = $state<'invite' | 'code'>('invite');
  let data = $state<Referrals | null>(null);
  let loading = $state(true);
  let problem = $state('');
  let code = $state('');
  let saving = $state(false);
  let copied = $state('');

  async function load() {
    loading = true; problem = ''; signedOut = false;
    try { data = await service.request({ kind: 'referrals' }); }
    catch (e) { signedOut = e === 'signed-out'; problem = t(settingsProblem(e)); }
    finally { loading = false; }
  }
  onMount(() => { void load(); });

  const clean = $derived(code.trim().toUpperCase());
  const valid = $derived(/^[A-F0-9]{12}$/.test(clean));
  async function apply(event: Event) {
    event.preventDefault();
    if (!valid || saving || !data?.can_claim) return;
    saving = true; problem = '';
    try { data = await service.request({ kind: 'apply_referral', code: clean, viewer: data.viewer }); code = ''; }
    catch (e) {
      problem = t(e === 'not-found' ? 'That referral code was not found.' : settingsProblem(e));
    }
    finally { saving = false; }
  }
  async function copy(text: string | null | undefined, which: string) {
    if (!text) return;
    problem = '';
    try { await navigator.clipboard.writeText(text); copied = which; setTimeout(() => { if (copied === which) copied = ''; }, 1600); } catch { problem = t('Couldn’t copy. Try again.'); manual = text; }
  }
  let manual = $state('');
  const claim = $derived(data?.claim);
  const status = $derived(!data ? '' : !data.active ? t('The referral program hasn’t opened yet.')
    : !data.open ? t('All rewards for this program have been reserved.')
    : data.invite_limit && (data.completed ?? 0) >= data.invite_limit ? t('You’ve reached your referral limit.') : '');
  const claimText = $derived(!claim ? '' : claim.status === 'paid' ? format('Your reward of {0} ORN has been paid.', data?.reward)
    : claim.status === 'qualified' ? format('You’ve qualified. Your reward of {0} ORN is awaiting payout.', data?.reward)
    : claim.status === 'closed' ? t('This referral closed before a reward was reserved.')
    : !claim.verified ? t('Code accepted. Link a wallet to start counting your mining hours.')
    : claim.hours >= (data?.hours_required ?? 0) ? t('Mining requirement met. Reward reservation is pending.')
    : t('Code accepted. Mine with your linked wallet to make progress.'));
  const expired = $derived(data?.open === true && !claim && data.can_claim === false);
</script>

<nav>
  <button aria-pressed={tab === 'invite'} onclick={() => tab = 'invite'}>{t('Invite users')}</button>
  <button aria-pressed={tab === 'code'} onclick={() => tab = 'code'}>{t('Enter code')}</button>
</nav>
{#if loading}<p class="dim">{t('Loading referrals…')}</p>
{:else if signedOut}
  <SignIn {service} onSignedIn={() => { onSignedIn?.(); void load(); }}/>
{:else if problem && !data}<p class="problem" role="alert">{problem}</p><button class="action" onclick={load}>{t('Try again')}</button>
{:else if !data?.active || (!data.open && !claim && tab === 'code')}
  <p class="dim">{status}</p>
{:else if tab === 'invite'}
  <h3>{data.open && !status ? t('Invite a friend to mine') : t('Referrals')}</h3>
  {#if data.open && data.can_invite && !status && data.code}
    <div class="share">
      <button class="code" onclick={() => copy(data?.code, 'code')}>{copied === 'code' ? t('Copied') : data.code}</button>
      {#if data.link}<button class="action" onclick={() => copy(data?.link, 'link')}>{copied === 'link' ? t('Copied') : t('Copy invite link')}</button>{/if}
    </div>
  {:else if data?.open && !data.can_invite && !status}
    <p class="dim">{t('Link a wallet to get your invite code.')}</p>
    <button class="action" onclick={manageWallets}>{t('Link wallet')}</button>
  {/if}
  {#if data?.active}
    <div class="stats">
      <div><b>{data.completed ?? 0} / {data.invite_limit}</b><span>{t('Qualified')}</span></div>
      <div><b>{data.open ? (data.invited ?? 0) - (data.completed ?? 0) : 0}</b><span>{t('In progress')}</span></div>
      <div><b>{typeof data.paid === 'number' ? data.paid.toLocaleString(settings.language) : data.paid ?? 0}</b><span>{t('ORN paid')}</span></div>
    </div>
  {/if}
  {#if status}<p class="dim">{status}</p>{/if}
  {#if data.open && !status}
  <ol>
    <li>{t('Share your invite link or code with a friend.')}</li>
    <li>{t('Have your friend download Orien and apply your code within 12 hours of creating their account.')}</li>
    <li>{format('Your friend links their wallet and earns mining rewards with it in {0} separate hours.', data.hours_required)}</li>
    <li>{format('You each earn {0} ORN. You can invite up to {1} friends.', data.reward, data.invite_limit)}</li>
  </ol>
  {/if}
{:else}
  {#if expired}
    <h3>{t('Your referral window has closed')}</h3>
    <p class="dim">{t('You can only enter a friend’s code during the first 12 hours after you create your Orien Network account. That time has passed for this account.')}</p>
  {:else}
    <h3>{claim ? t('Your referral progress') : t('Use a friend’s code')}</h3>
    {#if data?.can_claim}
      <form onsubmit={apply}>
        <input class="field" aria-label={t('Referral code')} placeholder={t('12-character code')} disabled={saving} maxlength="12" spellcheck="false" autocomplete="off" bind:value={code}/>
        <button class="action primary" disabled={!valid || saving}>{saving ? t('Saving…') : t('Apply code')}</button>
      </form>
    {/if}
    {#if claim && claim.status !== 'closed'}
      <p class="dim">{format('{0} / {1} mining hours', claim.hours, data.hours_required)}</p>
      <progress max={data.hours_required ?? 0} value={claim.hours}></progress>
    {/if}
    {#if claimText}<p class="dim">{claimText}</p>{/if}
    {#if claim && !claim.verified && claim.status !== 'closed'}<button class="action" onclick={manageWallets}>{t('Link wallet')}</button>{/if}
    {#if data.open && !claim}
    <ol>
      <li>{t('Sign in to your Orien Network account.')}</li>
      <li>{t('Enter your friend’s code within 12 hours of creating your account.')}</li>
      <li>{t('Link the wallet you’ll use for mining.')}</li>
      <li>{format('Earn mining rewards in {0} hourly checkpoints with that wallet.', data.hours_required)}</li>
      <li>{format('You and the friend who invited you each earn {0} ORN.', data.reward)}</li>
    </ol>
    {/if}
  {/if}
{/if}
{#if problem && data}<p class="problem" role="alert">{problem}</p>
  {#if manual}<input class="field" aria-label={t('Copy')} readonly value={manual} onclick={e => e.currentTarget.select()}/>{/if}
{/if}

<style>
  nav { display: flex; gap: 22px; border-bottom: 1px solid var(--stroke); margin-bottom: 18px; margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); color: var(--dim); }
  nav button { min-height: 40px; position: relative; }
  nav button[aria-pressed=true] { color: var(--ink); }
  nav button[aria-pressed=true]::after { content: ''; position: absolute; inset: auto 0 -1px; height: 2px; background: var(--accent); }
  h3 { font-size: 15px; font-weight: 560; margin: 0 0 14px; }
  .dim { color: var(--dim); line-height: 1.5; }
  .problem { color: var(--danger, #e5675d); }
  .share { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; margin-bottom: 16px; }
  .code { font: 600 15px ui-monospace, monospace; letter-spacing: .08em; padding: 8px 12px; border: 1px solid var(--stroke); border-radius: 8px; }
  .stats { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); overflow-wrap: anywhere; border: 1px solid var(--stroke); border-radius: 10px; margin-bottom: 14px; }
  .stats div { padding: 12px 14px; display: flex; flex-direction: column; gap: 3px; }
  .stats div + div { border-left: 1px solid var(--stroke); }
  .stats b { font-size: 18px; font-weight: 540; }
  .stats span { color: var(--dim); font-size: 12px; }
  ol { color: var(--dim); line-height: 1.6; padding-left: 20px; }
  form { display: flex; gap: 10px; margin-bottom: 14px; }
  .field { flex: 1; max-width: 220px; text-transform: uppercase; color: var(--ink); background: var(--background); padding: 8px 10px; border: 1px solid var(--stroke); border-radius: 6px; font: inherit; }
  progress { width: 100%; max-width: 320px; }
  /* iPhone: tabs 44 pt tall; the code and link buttons share the row; the
     code field takes the room beside Apply. */
  :global(.phone) nav button { min-height: 44px; }
  :global(.phone) .share > * { flex: 1 1 0; min-height: 44px; justify-content: center; text-align: center; }
  :global(.phone) .field { max-width: none; min-height: 44px; min-width: 0; }
  :global(.phone) progress { max-width: none; }
  /* iPhone: the three figures sit between two lines that reach both screen
     edges, as the Explorer's facts do, instead of in an outlined box. */
  :global(.phone) .stats { border-width: 1px 0; border-radius: 0; margin-inline: calc(var(--gutter, 16px) * -1); padding-inline: var(--gutter, 16px); margin-bottom: 18px; }
  :global(.phone) .stats div { padding: 14px 0 14px 14px; }
  :global(.phone) .stats div:first-child { padding-left: 0; }
</style>
