<script lang="ts">
  import Orien from './Orien.svelte';
  import type { Mood } from './orien.ts';
  import type { PetFace } from '../../services/pets.ts';

  // In a chat row or a profile button, leave activation to the parent.
  // Standalone avatars also open on tap or keyboard activation.
  let { pet, size, name, standalone = false }: {
    pet: PetFace & { mood?: Mood }; size: number; name?: string; standalone?: boolean;
  } = $props();
  const drawing = $derived({ seed: pet.seed, stage: pet.stage, evo: pet.evo, mood: pet.mood, outfit: pet.outfit });
  let anchor: HTMLElement;
  let mode = $state<'hover' | 'tap'>();
  const close = () => mode = undefined;

  function portrait(node: HTMLElement) {
    if (node instanceof HTMLDialogElement) {
      node.showModal();
    } else {
      // The top layer escapes scroll containers and transformed chat rows.
      node.showPopover();
      const rect = anchor.getBoundingClientRect();
      const w = node.offsetWidth, h = node.offsetHeight;
      const x = rect.right + 10 + w < innerWidth ? rect.right + 10 : rect.left - w - 10;
      node.style.left = Math.max(8, Math.min(innerWidth - w - 8, x)) + 'px';
      node.style.top = Math.max(8, Math.min(innerHeight - h - 8, rect.top + (rect.height - h) / 2)) + 'px';
    }
    const events = new AbortController();
    const signal = events.signal;
    window.addEventListener('keydown', e => { if (e.key === 'Escape') close(); }, { signal });
    window.addEventListener('resize', close, { signal });
    // A tap opens a centered modal. Only the hover preview follows a chat row.
    if (mode === 'hover') window.addEventListener('scroll', close, { capture: true, signal });
    // The legacy mobile thread can replace a whole row outside Svelte.
    const removed = new MutationObserver(() => { if (!node.isConnected) close(); });
    removed.observe(document.body, { childList: true, subtree: true });
    return { destroy: () => { events.abort(); removed.disconnect(); } };
  }
</script>

<span role="presentation" class="anchor" bind:this={anchor}
  onpointerenter={e => { if (e.pointerType === 'mouse' && 'showPopover' in anchor) mode = 'hover'; }}
  onpointerleave={() => { if (mode === 'hover') close(); }}>
  {#if standalone}
    <button type="button" class="zoom" aria-label={name || 'Orien'} aria-haspopup="dialog" onclick={() => mode = 'tap'}>
      <Orien {...drawing} {size} close/>
    </button>
  {:else}
    <Orien {...drawing} {size} close/>
  {/if}
</span>

{#snippet enlarged()}
  <Orien {...drawing} portrait size={212}/>
  {#if name}<strong>{name}</strong>{/if}
{/snippet}

{#if mode === 'hover'}
  <span class="portrait" popover="manual" use:portrait aria-hidden="true">{@render enlarged()}</span>
{:else if mode === 'tap'}
  <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_noninteractive_element_interactions (Escape is handled by the dialog) -->
  <dialog data-pet-portrait class="portrait" use:portrait aria-label={name || 'Orien'} onclose={close} onclick={close}>
    {@render enlarged()}
  </dialog>
{/if}

<style>
  .anchor, .zoom { display: inline-grid; place-items: center; line-height: 0; }
  .zoom { padding: 0; border: 0; background: none; cursor: zoom-in; border-radius: 50%; }
  .portrait {
    position: fixed; inset: 0; margin: auto; width: fit-content; height: fit-content;
    padding: 14px 14px 18px; text-align: center; overflow: hidden;
    color: #f7f6ff; background: radial-gradient(ellipse at 50% 44%, #343049, #181720 75%);
    border: 1px solid #ffffff26; border-radius: 24px; box-shadow: 0 14px 44px #08041250;
    cursor: zoom-out; line-height: 0;
  }
  .portrait[popover], .portrait[open] { display: grid; justify-items: center; gap: 8px; }
  .portrait[popover] { inset: auto; margin: 0; pointer-events: none; }
  dialog.portrait::backdrop { background: #09081566; }
  .portrait[popover]::backdrop { background: transparent; pointer-events: none; }
  strong { display: block; font: 600 15px/1.3 system-ui; overflow-wrap: anywhere; max-width: 212px; }
</style>
