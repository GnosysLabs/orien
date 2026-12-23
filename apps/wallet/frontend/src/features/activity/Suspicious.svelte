<script lang="ts">
  // Payments from lookalike addresses (services/lookalike.ts), tucked away so
  // their address is never the one at hand to copy.
  import type { Snippet } from 'svelte';
  import ShieldAlert from '@lucide/svelte/icons/shield-alert';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { display } from '../../preferences.svelte.ts';

  let { count, children }: { count: number; children: Snippet } = $props();
  const { t } = display();
  const id = $props.id();
  let open = $state(false);
</script>

<div class="suspicious" class:open>
  <button class="fold" aria-expanded={open} aria-controls={id} onclick={() => open = !open}>
    <ShieldAlert size={16}/><span>{t('Suspicious')} ({count})</span><ChevronDown size={15}/>
  </button>
  {#if open}
    <div {id}>
      <p>{t('Tiny payments from addresses made to look like ones you know. Don’t copy these addresses or send to them.')}</p>
      {@render children()}
    </div>
  {/if}
</div>

<style>
  .fold { display: flex; align-items: center; gap: 10px; min-height: 42px; font-size: 12.5px; color: var(--dim); text-align: left;
    width: calc(100% + var(--gutter, 0px) * 2); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  .suspicious { container: activity / inline-size; }
  .fold { border-top: 1px solid var(--stroke); }
  .open { border-bottom: 1px solid var(--stroke); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  .fold:hover { color: var(--ink); }
  .fold :global(svg) { flex: none; }
  .fold :global(svg:last-child) { margin-left: auto; transition: transform .15s; }
  .open .fold :global(svg:last-child) { transform: rotate(180deg); }
  p { color: var(--dim); font-size: 12.5px; line-height: 1.55; padding: 0 0 10px 26px; max-width: 70ch; }
</style>
