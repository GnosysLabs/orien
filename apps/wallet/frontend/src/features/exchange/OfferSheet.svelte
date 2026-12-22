<script lang="ts">
  import { lift } from '../../components/popup.ts';
  import ShareDialog from '../collectables/ShareDialog.svelte';
  import { sharing } from '../collectables/share.ts';
  import OfferCard from './OfferCard.svelte';
  import { offerLine, offerLink, type BoardOffer } from './share.ts';

  // The sheet that shares an open offer to the group chat, Community or a direct message.
  let { offer, solana, close }: { offer: BoardOffer; /** SOL's prices, for the card's. */ solana: unknown; close: () => void } = $props();
  const scope = sharing();
</script>

{#if scope?.viewer}
  <!-- Over the whole window, not just the panel it was opened from. -->
  <div><div use:lift><ShareDialog viewer={scope.viewer} url={offerLink(offer)} line={offerLine(offer.side, offer.orn, offer.sol)} {close}>
    {#snippet preview()}<div class="card"><OfferCard shared={offer} sample={{ offer, solana }}/></div>{/snippet}
  </ShareDialog></div></div>
{/if}

<style>
  .card { display: grid; justify-items: center; padding: 26px 22px; }
</style>
