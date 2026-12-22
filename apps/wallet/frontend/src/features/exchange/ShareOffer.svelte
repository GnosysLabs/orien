<script lang="ts">
  import Share2 from '@lucide/svelte/icons/share-2';
  import { display } from '../../preferences.svelte.ts';
  import { lift } from '../../components/popup.ts';
  import ShareDialog from '../collectables/ShareDialog.svelte';
  import { sharing } from '../collectables/share.ts';
  import OfferCard from './OfferCard.svelte';
  import { offerLine, offerLink, type BoardOffer } from './share.ts';

  // Shares one of this wallet's open offers to the group chat, Community or a direct message.
  let { offer, solana }: { offer: BoardOffer; /** SOL's prices, for the card's. */ solana: unknown } = $props();
  const { t } = display();
  const scope = sharing();
  // Kept as it was when the sheet opened: a fill meanwhile must not change what was typed about.
  let sharingNow = $state.raw<BoardOffer>();
</script>

{#if scope?.send && scope.viewer}
  <button type="button" class="action" title={t('Share offer')} aria-label={t('Share offer')} aria-haspopup="dialog"
    onclick={() => sharingNow = offer}><Share2 size={14}/><span>{t('Share offer')}</span></button>
  {#if sharingNow}
    {@const open = sharingNow}
    <!-- Over the whole window, not just the panel the button sits in. -->
    <div><div use:lift><ShareDialog viewer={scope.viewer} url={offerLink(open)} line={offerLine(open.side, open.orn, open.sol)} close={() => sharingNow = undefined}>
      {#snippet preview()}<div class="card"><OfferCard shared={open} sample={{ offer: open, solana }}/></div>{/snippet}
    </ShareDialog></div></div>
  {/if}
{/if}

<style>
  .action { display: inline-flex; align-items: center; gap: 7px; white-space: nowrap; }
  /* In a narrow Exchange the icon says it, so the order's own words keep their room. */
  @container (max-width: 900px) { .action span { display: none; } }
  .card { display: grid; justify-items: center; padding: 26px 22px; }
</style>
