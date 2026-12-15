<script lang="ts">
  import { onDestroy, type Snippet } from 'svelte';
  import Copy from '@lucide/svelte/icons/copy';
  import Check from '@lucide/svelte/icons/check';
  import Alert from '@lucide/svelte/icons/circle-alert';
  import { display } from '../preferences.svelte.ts';

  let { text, label, children }: { text: string; label: string; children?: Snippet } = $props();
  const { t } = display();
  let feedback = $state<'Copied' | 'Not available'>();
  let timer: ReturnType<typeof setTimeout>;
  onDestroy(() => clearTimeout(timer));

  async function copy() {
    clearTimeout(timer);
    try {
      await navigator.clipboard.writeText(text);
      feedback = 'Copied';
    } catch {
      feedback = 'Not available';
    }
    timer = setTimeout(() => feedback = undefined, 1800);
  }
</script>

<button class={children ? 'ui-chip contact-chip' : 'icon'} title={feedback ? t(feedback) : label} aria-label={label} onclick={copy}>
  {@render children?.()}
  {#if feedback === 'Copied'}<Check size={15}/>
  {:else if feedback}<Alert size={15}/>
  {:else}<Copy size={14}/>{/if}
  <span aria-live="polite">{feedback ? t(feedback) : ''}</span>
</button>

<style>
  button.icon { flex: none; min-height: 26px; min-width: 26px; }
  span { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
</style>
