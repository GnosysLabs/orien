<script lang="ts">
  import type { Snippet } from 'svelte';
  import { lift } from './popup.ts';
  import { phone } from '../platform.ts';

  /**
   * The one place a toast or a passing pop-up ("Copied", "+5 Rays",
   * "Couldn't reach Orien Network") sits: centred on the whole window,
   * sidebar included, not on the page that raised it. It is moved to the
   * wallet's root so no page's container, scroller or clipping can pull it
   * off centre. `edge` picks the top (under the page header) or the bottom.
   * The content keeps its own look; this only places it. On the phone a
   * page already spans the screen, so the content places itself there.
   */
  let { edge = 'top', children }: { edge?: 'top' | 'bottom'; children: Snippet } = $props();
</script>

{#if phone}
  {@render children()}
{:else}
  <!-- The wrapper stays where Svelte put it, so only the toast ever moves. -->
  <div class="mount"><div class="toast-place {edge}" use:lift>{@render children()}</div></div>
{/if}

<style>
  .mount { display: contents; }
  .toast-place { position: fixed; left: 50%; z-index: 40; width: max-content; max-width: calc(100vw - 32px);
    transform: translateX(-50%); }
  .top { top: 56px; }
  .bottom { bottom: 18px; }
</style>
