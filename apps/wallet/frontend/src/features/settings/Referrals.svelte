<script lang="ts">
  import { useWalletSettings } from './navigation.ts';
  import SignIn from './SignIn.svelte';
  import { onMount } from 'svelte';
  import { settingsProblem, type Referrals, type SettingsService } from '../../services/settings.ts';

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
    catch (e) { signedOut = e === 'signed-out'; problem = settingsProblem(e); }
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
    catch (e) { problem = settingsProblem(e); }
    finally { saving = false; }
  }
  async function copy(text: string | null | undefined, which: string) {
    if (!text) return;
    problem = '';
    try { await navigator.clipboard.writeText(text); copied = which; setTimeout(() => { if (copied === which) copied = ''; }, 1600); } catch { problem = 'Couldn’t copy automatically. Select and copy the text below.'; manual = text; }
  }
  let manual = $state('');
  const claim = $derived(data?.claim);
  const status = $derived(!data ? '' : !data.active ? 'The referral program hasn’t opened yet.'
    : !data.open ? 'All rewards for this program have been reserved.'
    : data.invite_limit && (data.completed ?? 0) >= data.invite_limit ? 'You’ve reached your referral limit.' : '');
  const claimText = $derived(!claim ? '' : claim.status === 'paid' ? 'Your referral reward has been paid.'
    : claim.status === 'qualified' ? 'You’ve qualified. Your reward is awaiting payout.'
    : claim.status === 'closed' ? 'This referral closed before a reward was reserved.'
    : !claim.verified ? 'Code accepted. Verify a wallet to start counting your mining hours.'
    : claim.hours >= (data?.hours_required ?? 0) ? 'Mining requirement met. Reward reservation is pending.'
    : 'Code accepted. Mine with your linked wallet to make progress.');
  const expired = $derived(data?.open === true && !claim && data.can_claim === false);
</script>

<nav>
  <button aria-pressed={tab === 'invite'} onclick={() => tab = 'invite'}>Invite users</button>
  <button aria-pressed={tab === 'code'} onclick={() => tab = 'code'}>Enter code</button>
</nav>
{#if loading}<p class="dim">Loading referrals…</p>
{:else if signedOut}
  <SignIn {service} onSignedIn={() => { onSignedIn?.(); void load(); }}/>
{:else if problem && !data}<p class="problem" role="alert">{problem}</p><button class="action" onclick={load}>Try again</button>
{:else if !data?.active || (!data.open && !claim && tab === 'code')}
  <p class="dim">{status}</p>
{:else if tab === 'invite'}
  <h3>{data.open && !status ? 'Invite a friend to mine' : 'Your referrals'}</h3>
  {#if data.open && data.can_invite && !status && data.code}
    <div class="share">
      <button class="code" onclick={() => copy(data?.code, 'code')}>{copied === 'code' ? 'Copied' : data.code}</button>
      {#if data.link}<button class="action" onclick={() => copy(data?.link, 'link')}>{copied === 'link' ? 'Copied' : 'Copy invite link'}</button>{/if}
    </div>
  {:else if data?.open && !data.can_invite && !status}
    <p class="dim">Verify a wallet to get your invite code.</p>
    <button class="action" onclick={manageWallets}>Verify wallet</button>
  {/if}
  {#if data?.active}
    <div class="stats">
      <div><b>{data.completed ?? 0} / {data.invite_limit}</b><span>Qualified</span></div>
      <div><b>{data.open ? (data.invited ?? 0) - (data.completed ?? 0) : 0}</b><span>In progress</span></div>
      <div><b>{data.paid ?? 0}</b><span>ORN paid</span></div>
    </div>
  {/if}
  {#if status}<p class="dim">{status}</p>{/if}
  {#if data.open && !status}
  <ol>
    <li>Share your invite link or code with a friend.</li>
    <li>Your friend downloads Orien and applies your code within 12 hours of creating their account.</li>
    <li>Your friend links their wallet and earns mining rewards with it in {data.hours_required} separate hours.</li>
    <li>You each earn {data.reward} ORN. You can invite up to {data.invite_limit} friends.</li>
  </ol>
  {/if}
{:else}
  {#if expired}
    <h3>Your referral window has closed</h3>
    <p class="dim">You can only enter a friend’s code during the first 12 hours after you create your Orien Network account.</p>
  {:else}
    <h3>{claim ? 'Your referral progress' : 'Use a friend’s code'}</h3>
    {#if data?.can_claim}
      <form onsubmit={apply}>
        <input class="field" aria-label="Referral code" placeholder="12-character code" disabled={saving} maxlength="12" spellcheck="false" autocomplete="off" bind:value={code}/>
        <button class="action primary" disabled={!valid || saving}>{saving ? 'Applying…' : 'Apply code'}</button>
      </form>
    {/if}
    {#if claim && claim.status !== 'closed'}
      <p class="dim">{claim.hours} / {data?.hours_required ?? 0} mining hours</p>
      <progress max={data?.hours_required ?? 0} value={claim.hours}></progress>
    {/if}
    {#if claimText}<p class="dim">{claimText}</p>{/if}
    {#if claim && !claim.verified && claim.status !== 'closed'}<button class="action" onclick={manageWallets}>Verify wallet</button>{/if}
    {#if data.open && !claim}
    <ol>
      <li>Sign in to your Orien Network account.</li>
      <li>Enter your friend’s code within 12 hours of creating your account.</li>
      <li>Link the wallet you’ll use for mining.</li>
      <li>Earn mining rewards in {data.hours_required} hourly checkpoints with that wallet.</li>
      <li>You and the friend who invited you each earn {data.reward} ORN.</li>
    </ol>
    {/if}
  {/if}
{/if}
{#if problem && data}<p class="problem" role="alert">{problem}</p>
  {#if manual}<input class="field" aria-label="Copy manually" readonly value={manual} onclick={e => e.currentTarget.select()}/>{/if}
{/if}

<style>
  nav { display: flex; gap: 22px; border-bottom: 1px solid var(--stroke); margin-bottom: 18px; color: var(--dim); }
  nav button { min-height: 40px; position: relative; }
  nav button[aria-pressed=true] { color: var(--ink); }
  nav button[aria-pressed=true]::after { content: ''; position: absolute; inset: auto 0 -1px; height: 2px; background: var(--accent); }
  h3 { font-size: 15px; font-weight: 560; margin: 0 0 14px; }
  .dim { color: var(--dim); line-height: 1.5; }
  .problem { color: var(--danger, #e5675d); }
  .share { display: flex; gap: 10px; align-items: center; margin-bottom: 16px; }
  .code { font: 600 15px ui-monospace, monospace; letter-spacing: .08em; padding: 8px 12px; border: 1px solid var(--stroke); border-radius: 8px; }
  .stats { display: grid; grid-template-columns: repeat(3, 1fr); border: 1px solid var(--stroke); border-radius: 10px; margin-bottom: 14px; }
  .stats div { padding: 12px 14px; display: flex; flex-direction: column; gap: 3px; }
  .stats div + div { border-left: 1px solid var(--stroke); }
  .stats b { font-size: 18px; font-weight: 540; }
  .stats span { color: var(--dim); font-size: 12px; }
  ol { color: var(--dim); line-height: 1.6; padding-left: 20px; }
  form { display: flex; gap: 10px; margin-bottom: 14px; }
  .field { flex: 1; max-width: 220px; text-transform: uppercase; color: var(--ink); background: var(--background); padding: 8px 10px; border: 1px solid var(--stroke); border-radius: 6px; font: inherit; }
  progress { width: 100%; max-width: 320px; }
</style>
