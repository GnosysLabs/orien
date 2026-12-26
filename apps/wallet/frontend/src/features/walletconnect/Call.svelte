<script lang="ts">
  // What a transaction does: the money large, then everything else that was read from it.
  import { display } from '../../preferences.svelte.ts';
  import { callDetails, callParts } from './copy.ts';
  let { details, part = 'main' }: { details: string; part?: 'main' | 'more' } = $props();
  const words = display();
  const parts = $derived(callParts(details));
</script>

{#if part === 'main'}
  {#each parts.money as line}<strong class="wc-amount">{callDetails(line, words)}</strong>{/each}
  {#if parts.main}<pre>{callDetails(parts.main, words)}</pre>{/if}
{:else if parts.more}<pre>{callDetails(parts.more, words)}</pre>{/if}

<style>
  strong.wc-amount { font-size:23px; margin-bottom:12px; letter-spacing:-.5px; }
  strong + strong { margin-top:-6px; }
</style>
