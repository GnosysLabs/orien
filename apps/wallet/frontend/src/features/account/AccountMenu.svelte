<script lang="ts">
  import { portal } from '../../platform.ts';
  import { display } from '../../preferences.svelte.ts';
  import { onDestroy, onMount } from 'svelte';
  import LogOut from '@lucide/svelte/icons/log-out';
  import User from '@lucide/svelte/icons/user-round';
  import Wallet from '@lucide/svelte/icons/wallet';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Book from '@lucide/svelte/icons/book-open';
  import { passport } from '../passport/context.ts';
  import { menuKey, popup } from '../../components/popup.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { frameOf, named } from '../looks/looks.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import Sign from '../looks/Sign.svelte';
  import { setupRobots } from '../../services/robots.ts';
  import type { Account } from './account.svelte.ts';

  // The signed-in Orien Network account, on every screen's top bar.
  let { account, onView, onEdit, onWallets, onSignedOut }: {
    account: Account; onView(name: string): void; onEdit(): void; onWallets(): void; onSignedOut(): void;
  } = $props();
  const { t } = display();
  const openPassport = passport();
  onDestroy(setupRobots());

  const you = $derived(account.you);
  // What you wear from the Rays shop, as soon as it changes.
  const look = $derived(you ? lookOf({ id: you.id, name: you.name }) : undefined);
  const frame = $derived(frameOf(look));
  let open = $state(false);
  let failure = $state(false);
  let trigger = $state<HTMLButtonElement>();

  onMount(() => {
    if (account.you === undefined && !account.loading) void account.refresh();
    const poll = setInterval(() => { if (!document.hidden) void account.refresh(); }, 120_000);
    return () => clearInterval(poll);
  });
  async function signOut() {
    failure = false;
    try { await account.signOut(); open = false; onSignedOut(); }
    catch { failure = true; }
  }
</script>

{#if you}
  {#snippet picture(size: number)}<img src={you.src} width={size} height={size} alt=""/>{/snippet}
  {#snippet avatar(size: number)}
    {#if !you.src}<Avatar name={you.name} id={you.id} {look} {size}/>
    {:else if frame}
      <span class="look-frame look-{frame.art}" class:look-shaped={frame.shaped} aria-hidden="true" style:--s="{size}px" style:--look-tone={frame.tone}
        style:width={size + 'px'} style:height={size + 'px'}>{@render picture(size)}</span>
    {:else}{@render picture(size)}{/if}
  {/snippet}
  <div class="wrap">
    <button bind:this={trigger} onkeydown={menuKey} class="icon me" aria-label={t('Your profile')} title={you.name} aria-haspopup="menu" aria-expanded={open} onclick={() => { open = !open; if (open) void account.refresh(); }}>
      {@render avatar(24)}
    </button>
    {#if open && trigger}
      <div class="dropdown" role="menu" aria-label={t('Your profile')} use:popup={{ trigger, close: () => open = false, align: 'end' }}>
        <div class="who">{@render avatar(30)}<b><span class="crop" use:named={look}>{you.name}</span><Sign {look} size={15}/></b></div>
        {#if failure}<div class="who bad" role="alert">{t('Couldn’t sign out. Try again.')}</div>{/if}
        <button role="menuitem" onclick={() => { open = false; onView(you!.name); }}><span>{t('View Profile')}</span><User size={15}/></button>
        {#if openPassport}
          <button role="menuitem" onclick={() => { open = false; openPassport(); }}><span>My Passport</span><Book size={15}/></button>
        {/if}
        <button role="menuitem" onclick={() => { open = false; onEdit(); }}><span>{t('Edit Profile')}</span><Pencil size={15}/></button>
        <button role="menuitem" onclick={() => { open = false; onWallets(); }}><span>{t(portal ? 'Link a wallet' : 'Manage wallets')}</span><Wallet size={15}/></button>
        <button role="menuitem" class="bad" disabled={account.leaving} onclick={signOut}><span>{t('Sign Out')}</span><LogOut size={15}/></button>
      </div>
    {/if}
  </div>
{:else if you === null && portal}<!-- Sign in is in the website's bar, right above. -->
{:else if you === null}
  {#if openPassport}<button class="action" onclick={() => openPassport()}>Passport preview</button>{/if}
  <button class="action" onclick={onEdit}>{t('Sign in')}</button>
{:else}
  {#if openPassport}<button class="icon" aria-label="Passport preview" title="Passport preview" onclick={() => openPassport()}><Book size={16}/></button>{/if}
  <span class="icon" style:visibility="hidden" aria-hidden="true"></span>
{/if}

<style>
  .wrap { display: flex; }
  .me { padding: 0; border-radius: 50%; overflow: visible; }
  img { border-radius: 50%; object-fit: cover; aspect-ratio: 1; }
  .who { display: flex; align-items: center; gap: 9px; padding: 7px 10px 8px; border-bottom: 1px solid var(--stroke); margin-bottom: 4px; color: var(--ink); font-size: 13px; }
  .who b { display: flex; align-items: center; min-width: 0; }
  .crop { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dropdown button { justify-content: space-between; }
  .dropdown button :global(svg) { color: var(--dim); }
  .bad, .bad :global(svg) { color: var(--danger, #e5675d) !important; }
</style>
