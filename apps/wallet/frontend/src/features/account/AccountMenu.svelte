<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import LogOut from '@lucide/svelte/icons/log-out';
  import User from '@lucide/svelte/icons/user-round';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Avatar from '../messages/Avatar.svelte';
  import { setupRobots } from '../../services/robots.ts';
  import type { Account } from './account.svelte.ts';

  // The signed-in Orien Network account, on every screen's top bar.
  let { account, onView, onEdit, onSignedOut }: {
    account: Account; onView(name: string): void; onEdit(): void; onSignedOut(): void;
  } = $props();
  onDestroy(setupRobots());

  const you = $derived(account.you);
  let open = $state(false);
  let failure = $state(false);
  let box = $state<HTMLDivElement>();

  function outside(event: Event) {
    if (open && box && event.target instanceof Node && !box.contains(event.target)) open = false;
  }
  function keys(event: KeyboardEvent) {
    if (open && event.key === 'Escape') { event.stopPropagation(); open = false; }
  }
  onMount(() => {
    document.addEventListener('pointerdown', outside, true);
    document.addEventListener('keydown', keys, true);
    if (account.you === undefined && !account.loading) void account.refresh();
    const poll = setInterval(() => { if (!document.hidden) void account.refresh(); }, 120_000);
    return () => { clearInterval(poll); document.removeEventListener('pointerdown', outside, true); document.removeEventListener('keydown', keys, true); };
  });
  async function signOut() {
    failure = false;
    try { await account.signOut(); open = false; onSignedOut(); }
    catch { failure = true; }
  }
</script>

{#if you}
  <div class="wrap" bind:this={box}>
    <button class="icon me" aria-label="Your profile" title={you.name} aria-haspopup="menu" aria-expanded={open} onclick={() => { open = !open; if (open) void account.refresh(); }}>
      {#if you.src}<img src={you.src} width="24" height="24" alt=""/>
      {:else}<Avatar name={you.name} size={24}/>{/if}
    </button>
    {#if open}
      <div class="menu" role="menu">
        <div class="who"><b>{you.name}</b></div>
        {#if failure}<div class="who bad" role="alert">Couldn’t sign out. Try again.</div>{/if}
        <button role="menuitem" onclick={() => { open = false; onView(you!.name); }}><span>View Profile</span><User size={15}/></button>
        <button role="menuitem" onclick={() => { open = false; onEdit(); }}><span>Edit Profile</span><Pencil size={15}/></button>
        <button role="menuitem" class="bad" disabled={account.leaving} onclick={signOut}><span>Sign Out</span><LogOut size={15}/></button>
      </div>
    {/if}
  </div>
{:else if you === null}
  <button class="action" onclick={onEdit}>Sign in</button>
{:else}
  <span class="icon" style:visibility="hidden" aria-hidden="true"></span>
{/if}

<style>
  .wrap { position: relative; display: flex; }
  .me { padding: 0; border-radius: 50%; overflow: hidden; }
  .me img { border-radius: 50%; object-fit: cover; }
  .menu { position: absolute; right: 0; top: calc(100% + 8px); z-index: 50; min-width: 200px; padding: 5px; display: flex; flex-direction: column;
    background: var(--rail); border: 1px solid var(--stroke); border-radius: 10px; box-shadow: 0 10px 30px #0005; }
  .who { padding: 7px 10px 8px; border-bottom: 1px solid var(--stroke); margin-bottom: 4px; color: var(--ink); font-size: 13px; }
  .menu button { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 8px 10px; border-radius: 6px; font-size: 13px; text-align: left; color: var(--ink); }
  .menu button :global(svg) { color: var(--dim); }
  .menu button:hover { background: var(--surface); }
  .bad, .bad :global(svg) { color: var(--danger, #e5675d) !important; }
</style>
