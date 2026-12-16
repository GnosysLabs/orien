<script lang="ts">
  import type { Label } from '../../labels.ts';
  import { phone } from '../../platform.ts';
  import type { Identity } from '../account/account.svelte.ts';
  import { useProfiles } from '../activity/profiles.ts';
  import Avatar from '../messages/Avatar.svelte';
  import UserLabel from '../messages/UserLabel.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { onMount, tick } from 'svelte';
  import BadgeCheck from '@lucide/svelte/icons/badge-check';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Mark from '../../components/Mark.svelte';
  import CopyButton from '../../components/CopyButton.svelte';
  import { walletProblem, type WalletManager, type Links, type Review } from '../../services/management.ts';
  import type { SettingsService } from '../../services/settings.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import AddWallet from './AddWallet.svelte';
  import SignIn from './SignIn.svelte';

  const { t, format } = display();
  let { manager, snapshot, service, choose, refreshWallet, onChanged, identity }: {
    identity?: Identity | null;
    manager: WalletManager; snapshot: Snapshot; service?: SettingsService;
    choose: (address: string) => void; refreshWallet: () => Promise<void> | undefined;
    onChanged?: () => void;
  } = $props();
  type Mode = 'edit' | 'forget' | 'unlink' | 'review';
  const profiles = useProfiles();
  let links = $state.raw<Links>();
  // The title bar may already have the photo, even on desktop builds
  // whose wallet list only includes the account ID and name.
  const viewer = $derived(identity && identity.id === links?.account ? identity : undefined);
  const picture = $derived(links?.picture || viewer?.picture);
  const loadPicture = (file: string) => viewer?.src && viewer.picture === file
    ? Promise.resolve(viewer.src) : profiles().picture(file);
  let loading = $state(true);
  let signedOut = $state(false);
  let networkIssue = $state('');
  let query = $state('');
  let adding = $state(false);
  let mode = $state<Mode>();
  let selected = $state('');
  let name = $state('');
  let emoji = $state('');
  let review = $state.raw<Review>();
  let busy = $state('');
  let issue = $state('');
  let editor = $state<HTMLInputElement>();
  const owner = $derived(snapshot.overview.address);
  const local = $derived(snapshot.wallets ?? []);
  const rows = $derived.by(() => {
    const addresses = new Set([owner, ...local.map(w => w.address), ...(links?.wallets ?? []).map(w => w.address)]);
    return Array.from(addresses, address => {
      const wallet = local.find(w => w.address === address);
      const link = links?.wallets.find(w => w.address === address);
      const sol = wallet?.solanaAddress ?? (address === owner ? snapshot.solanaAddress : null) ?? link?.solanaAddress;
      const linked = !!(link?.verified && link.solanaAddress && link.bitcoin && link.evm);
      const status = linked ? t('Linked') : link?.verified ? t('ORN linked') : link?.submitted ? t('Awaiting confirmation')
        : link ? t('In progress') : t('Not linked yet');
      return { address, wallet, link, sol, linked, status, title: wallet?.name || link?.name || t('Network wallet') };
    });
  });
  const matches = $derived(rows.filter(r => [r.title, r.address, r.sol, r.link?.bitcoin, r.link?.evm].join(' ').toLowerCase().includes(query.trim().toLowerCase())));
  const disabled = $derived(adding || !!busy);
  const icons = ['', '💎', '🌙', '⚡️', '🌱', '🔑', '🪐', '💼', '🚀', '⭐️', '🦊', '🌊'];

  onMount(() => { void refresh(); });

  async function load() {
    loading = true;
    signedOut = false;
    networkIssue = '';
    try { links = await manager.list(); }
    catch (error) {
      links = undefined;
      if (error === 'signed-out') signedOut = true;
      else networkIssue = walletProblem(error, t);
    } finally { loading = false; }
  }

  export async function refresh() {
    if (busy || adding) return;
    reset();
    await load();
  }

  function reset() {
    mode = undefined;
    review = undefined;
    issue = selected = '';
  }

  async function edit(address: string) {
    reset();
    const row = local.find(w => w.address === address);
    if (!row) return;
    selected = address;
    mode = 'edit';
    name = row.name;
    emoji = row.icon ?? '';
    await tick();
    editor?.select();
  }

  async function quote(address: string) {
    if (!links || disabled) return;
    reset();
    selected = address;
    busy = t('Checking Orien Network…');
    const account = links.account;
    try {
      review = await manager.quote(address, account);
      mode = 'review';
    } catch (error) {
      issue = walletProblem(error, t);
      await load();
    } finally { busy = ''; }
  }

  // The words appear only in a native window, after system approval.
  async function recover(address: string) {
    if (disabled) return;
    issue = '';
    busy = t('Waiting for approval…');
    try { await manager.change({ kind: 'recovery', address }); }
    catch (error) { if (error !== 'Cancelled.') issue = walletProblem(error, t); }
    finally { busy = ''; }
  }

  async function apply() {
    if (disabled || !selected || !mode) return;
    const address = selected;
    const action = mode;
    issue = '';
    busy = action === 'review' ? t('Linking…') : t('Saving…');
    try {
      if (action === 'edit') {
        const row = local.find(w => w.address === address);
        if (!row || !name.trim()) return;
        if (name.trim() !== row.name) await manager.change({ kind: 'rename', address, name: name.trim() });
        if (emoji !== (row.icon ?? '')) await manager.change({ kind: 'icon', address, emoji });
      } else if (action === 'forget') {
        await manager.change({ kind: 'forget', address });
      } else if (links && action === 'unlink') {
        await manager.change({ kind: 'unlink', account: links.account, address });
      } else if (links && review && action === 'review') {
        await manager.change({ kind: 'confirm', account: links.account, address, to: review.to, payment: review.payment });
      }
      reset();
      if (action === 'review' || action === 'unlink') onChanged?.();
    } catch (error) {
      issue = walletProblem(error, t);
      if (action !== 'edit') mode = undefined;
    } finally {
      void refreshWallet();
      if (action === 'review' || action === 'unlink') await load();
      busy = '';
    }
  }
</script>

{#snippet addressLine(label: string, value: string)}
  <div class="address">
    <span>{label}</span><code dir="ltr" title={value}>{value}</code>
    <CopyButton text={value} label={format('Copy {0} address', label)}/>
  </div>
{/snippet}

<AddWallet receive={manager.receive} disabled={!!busy} onOpen={open => { adding = open; reset(); }}
  save={async (name, restore) => choose(await manager.add(name, restore))}/>

{#if !adding}
<div class="network">
  {#if loading}
    <p role="status">{t('Checking Orien Network…')}</p>
  {:else if links}
    {@const [before, after] = t('Linked wallets appear on {0}’s Orien Network profile.').split('{0}')}
    <p>{before}<strong><UserLabel person={{ name: links.name, picture }} load={loadPicture} label={'@' + links.name} size={22}/></strong>{after}</p>
  {:else if signedOut && service}
    <SignIn {service} onSignedIn={() => { onChanged?.(); void load(); }}/>
  {:else}
    <p role="alert">{networkIssue || t('Sign in to Orien Network to link a wallet.')}</p>
    <button class="action" disabled={disabled} onclick={refresh}>{t('Try again')}</button>
  {/if}
</div>
{#if rows.length > 5 || query}
  <input type="search" class="field search" aria-label={t('Search wallets')} placeholder={t('Search wallets')}
    disabled={disabled || !!mode} autocomplete="off" spellcheck="false" bind:value={query}/>
{/if}
{#each matches as row (row.address)}
  {@const { address, title, wallet, sol, linked, status, link } = row}
  {@const current = owner === address}
  {@const active = selected === address}
  <section aria-label={title}>
    <div class="line">
      <span class="glyph">{#if wallet?.icon}{wallet.icon}{:else}<Mark size={20}/>{/if}</span>
      <h3>{title}</h3>
      {#if current}<small class="ui-chip">{t('Current')}</small>{:else if !wallet}<small class="ui-chip">{t('Profile only')}</small>{/if}
      {#if links}<span class="status ui-chip" class:linked>{#if linked}<BadgeCheck size={15}/>{/if}{status}</span>{/if}
    </div>
    {@render addressLine('ORN', address)}
    {#if sol}{@render addressLine('Solana', sol)}{/if}
    {#if link?.bitcoin}{@render addressLine('Bitcoin', link.bitcoin)}{/if}
    {#if link?.evm}{@render addressLine('EVM', link.evm)}{/if}
    {#if active && mode === 'edit'}
      <form class="detail" onsubmit={e => { e.preventDefault(); void apply(); }}>
        <input class="field" aria-label={t('Wallet name')} maxlength="24" autocomplete="off" disabled={!!busy} bind:this={editor} bind:value={name}/>
        <div class="icons">
          {#each icons as icon}
            <button type="button" class="icon" aria-label={icon || t('Default icon')} aria-pressed={emoji === icon}
              disabled={!!busy} onclick={() => emoji = icon}>{#if icon}{icon}{:else}<Mark size={16}/>{/if}</button>
          {/each}
        </div>
        <div class="line">
          <button class="action primary" disabled={!!busy || !name.trim()}>{t('Save')}</button>
          <button class="action" type="button" disabled={!!busy} onclick={() => recover(address)}>{t('Recovery phrase')}</button>
          <button class="action" type="button" disabled={!!busy} onclick={reset}>{t('Cancel')}</button>
          {#if !current && !wallet?.shared}
            <button class="link danger end" type="button" disabled={!!busy} onclick={() => mode = 'forget'}>{t('Forget wallet')}</button>
          {/if}
        </div>
      </form>
    {:else if active && mode === 'review' && review && links}
      <div class="detail">
        <strong class="line">
          <Avatar name={links.name} file={picture} load={loadPicture} size={26}/>
          {format('Link {0} to {1}', title, '@' + links.name)}
        </strong>
        <p>{t('Your ORN, Solana, Bitcoin and shared EVM addresses will be public under your username. Anyone can look up their balances.')}</p>
        {#if review.payment}
          {@render addressLine(t('Send to'), review.to)}
          <dl>
            <dt>{t('Wallet linking fee')}</dt><dd>{review.payment} ORN</dd>
            <dt>{t('Network fee')}</dt><dd>{review.fee} ORN</dd>
            <dt>{t('Total')}</dt><dd>{review.total} ORN</dd>
          </dl>
        {:else}
          <p>{review.waiting ? t('Your ORN payment was submitted.') : t('ORN is already linked.')} {t('No additional payment is needed.')}</p>
        {/if}
        <div class="line">
          <button class="action primary" disabled={!!busy} onclick={apply}>{review.payment ? t('Send and link') : t('Finish linking')}</button>
          <button class="action" disabled={!!busy} onclick={() => { reset(); void load(); }}>{t('Cancel')}</button>
        </div>
      </div>
    {:else if active && (mode === 'forget' || mode === 'unlink')}
      <div class="detail">
        {#if mode === 'forget'}
          <p>{phone ? t('Remove this wallet from the list on this iPhone? Its file and Network link will stay in place. Make sure you have a backup.' as Label) : t('Remove this wallet from the list on this computer? Its file and Network link will stay in place. Make sure you have a backup.')}</p>
        {:else if links}
          {@const [before, after] = t('Remove this wallet from {0}’s profile? Your local wallet and funds stay in place. Linking again may require a new payment.').split('{0}')}
          <p>{before}<UserLabel person={{ name: links.name, picture }} load={loadPicture} label={'@' + links.name} size={22}/>{after}</p>
        {/if}
        <div class="line">
          <button class="action danger" disabled={!!busy} onclick={apply}>{mode === 'forget' ? t('Forget wallet') : t('Unlink wallet')}</button>
          <button class="action" disabled={!!busy} onclick={reset}>{t('Cancel')}</button>
        </div>
      </div>
    {:else}
      <div class="line actions">
        {#if wallet && links && !linked}
          <button class="action" disabled={disabled || loading} onclick={() => quote(address)}>
            {link?.verified || link?.submitted ? t('Finish linking') : t('Link wallet')}
          </button>
        {/if}
        {#if wallet && !current}<button class="action" disabled={disabled} onclick={() => choose(address)}>{t('Switch to wallet')}</button>{/if}
        {#if wallet}<button class="action" disabled={disabled} onclick={() => edit(address)}><Pencil size={13}/>{t('Edit')}</button>{/if}
        {#if link}
          <button class="link end" disabled={disabled || loading} onclick={() => { reset(); selected = address; mode = 'unlink'; }}>
            {link.verified ? t('Unlink') : t('Cancel linking')}
          </button>
        {/if}
      </div>
    {/if}
    {#if active && busy}<p class="feedback" role="status">{busy}</p>{/if}
    {#if active && issue}<p class="feedback" role="alert">{issue}</p>{/if}
  </section>
{:else}
  <p>{t('No matching wallets.')}</p>
{/each}
{/if}

<style>
  .network { margin: 16px 0 20px; }
  .network button { margin-top: 10px; }
  p, small, .status, .address, .link, dt { color: var(--dim); }
  p { line-height: 1.55; }
  strong, h3 { color: var(--ink); font-weight: 540; }
  .search { margin-bottom: 12px; }
  section { border-top: 1px solid var(--stroke); padding-block: 18px; margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  .line, .status, .icons { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; }
  .glyph { display: grid; place-items: center; font-size: 19px; }
  h3 { font-size: 15px; }
  small, .status, .link { font-size: 12px; }
  .status { margin-left: auto; gap: 5px; }
  .linked { color: var(--good); background: color-mix(in srgb, var(--good) 12%, transparent); }
  .address { display: grid; grid-template-columns: 74px minmax(0,1fr) 28px; align-items: center; gap: 7px; font-size: 11.5px; }
  .line + .address, .actions, .feedback, .detail { margin-top: 10px; }
  code { font: 11.5px/1.55 ui-monospace, Menlo, monospace; user-select: text; -webkit-user-select: text; overflow-wrap: anywhere; color: var(--ink); }
  .end { margin-left: auto; }
  .link { padding: 6px 0; }
  .link:enabled:hover, .link:focus-visible { color: var(--ink); }
  .link:focus-visible { background: var(--selected); border-radius: 4px; }
  .detail { display: grid; gap: 12px; padding: 14px; background: var(--rail); border-radius: 7px; }
  .icons { gap: 4px; }
  .icons button { font-size: 16px; }
  .danger, [role=alert] { color: var(--danger, #e5675d); }
  dl { display: grid; grid-template-columns: 1fr auto; gap: 6px; }
  dd { text-align: right; font-variant-numeric: tabular-nums; }
  dt:last-of-type, dd:last-of-type { font-weight: 560; color: var(--ink); }
  /* iPhone: labels on one line, copy buttons in line with the address. */
  :global(.phone) .address { grid-template-columns: 88px minmax(0, 1fr) 36px; }
  :global(.phone) .address span { white-space: nowrap; }
  :global(.phone) .address :global(button) { min-width: 36px; min-height: 36px; }
  :global(.phone) .detail { padding: 14px 16px; }
</style>
