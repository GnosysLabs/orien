<script lang="ts">
  import Share2 from '@lucide/svelte/icons/share-2';
  import { lift } from '../../components/popup.ts';
  import { display } from '../../preferences.svelte.ts';
  import ShareDialog from '../collectables/ShareDialog.svelte';
  import { sharing } from '../collectables/share.ts';

  // Shares a picture of the price chart, as it is when pressed, to the group chat, Community or a direct message.
  let { take }: { take: () => Promise<string> } = $props();
  const { t } = display();
  const scope = sharing();
  let picture = $state.raw<string>();
  let busy = false;
  async function share() {
    if (busy) return;
    busy = true;
    try { picture = await take(); }
    catch { /* The chart closed meanwhile: there is nothing to share. */ }
    finally { busy = false; }
  }
</script>

{#if scope?.send && scope.viewer}
  <button type="button" title={t('Share chart')} aria-label={t('Share chart')} aria-haspopup="dialog" onclick={share}><Share2 size={15}/></button>
  {#if picture}
    <!-- Over the whole window, not just the chart it was opened from. -->
    <div><div use:lift><ShareDialog viewer={scope.viewer} {picture} close={() => picture = undefined}>
      {#snippet preview()}<img src={picture} alt={t('ORN / SOL price chart')}/>{/snippet}
    </ShareDialog></div></div>
  {/if}
{/if}

<style>
  button { flex: none; display: grid; place-items: center; width: 30px; height: 30px; margin: 0 -8px 0 auto; border-radius: 8px; color: var(--dim); }
  button:hover { color: var(--ink); background: var(--selected); }
  img { display: block; width: 100%; aspect-ratio: 16 / 9; }
</style>
