<script lang="ts">
  import type { Component, Snippet } from 'svelte';
  import MembersOnly from '../../components/MembersOnly.svelte';

  // A page only members open, while nobody is signed in: its own title bar over the Members only card.
  // The page itself isn't there, so it asks Orien Network for nothing.
  let { title, icon: Icon, why, signIn, menu, banner }: {
    title: string; icon: Component<{ size?: number }>; why: string; signIn: () => void; menu: Snippet; banner?: Snippet<[boolean?, boolean?]>;
  } = $props();
</script>

<div class="members-page">
  <header data-tauri-drag-region>
    {@render menu()}
    <h1><Icon size={16}/>{title}</h1>
    <div class="drag" data-tauri-drag-region></div>
    {@render banner?.(false)}
  </header>
  <main><MembersOnly {why} {signIn}/></main>
</div>

<style>
  .members-page { height: 100%; display: grid; grid-template-rows: 50px minmax(0, 1fr); }
  header { display: flex; align-items: center; gap: 10px; padding: 0 20px 0 var(--traffic, 26px); border-bottom: 1px solid var(--stroke); color: var(--dim); }
  h1 { display: flex; align-items: center; gap: 8px; font-size: 13px; font-weight: 540; color: var(--ink); white-space: nowrap; }
  .drag { flex: 1; align-self: stretch; }
  main { margin-left: var(--inset, 0px); min-width: 0; overflow-y: auto; container-type: inline-size; }
  main > :global(.members) { margin: clamp(14px, 3cqi, 40px); }
</style>
