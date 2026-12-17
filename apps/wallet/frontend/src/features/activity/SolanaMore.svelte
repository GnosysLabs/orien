<script lang="ts">
  import type { PortfolioClient } from '../../services/portfolio.ts';
  import type { SolanaPages } from './solanaPages.svelte.ts';
  let { pages, client }: { pages: SolanaPages; client?: PortfolioClient } = $props();
</script>

{#if pages.incomplete}<p role="status">Some older payments could not be loaded.</p>{/if}
{#if pages.next && client}
  <button class="action" disabled={pages.busy} onclick={() => client && pages.load(client)}>
    {pages.busy ? 'Loading…' : pages.failed ? 'Retry older activity' : 'Load older activity'}
  </button>
{/if}

<style>
  button, p { display: block; text-align: center; margin: 16px auto; }
  p { color: var(--dim); font-size: 12px; }
</style>
