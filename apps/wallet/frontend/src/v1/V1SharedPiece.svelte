<script lang="ts">
  import { untrack } from 'svelte';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import SharedCard from '../features/collectables/SharedCard.svelte';
  import VideoCard from '../features/orientube/VideoCard.svelte';
  import type { SharedVideo } from '../features/orientube/share.ts';
  import OfferCard from '../features/exchange/OfferCard.svelte';
  import { boardPath, type OfferRef } from '../features/exchange/share.ts';
  import { setSharing, type Piece, type Sharing } from '../features/collectables/share.ts';
  import { collectablesClient } from './collectables-client.ts';
  import type { Invoke } from './crew-client.ts';
  import './phone-pieces.css';

  let { language, piece, viewer, current, invoke, open, watch }: {
    language: string; piece: Piece | SharedVideo | OfferRef; viewer?: number | null; current: () => boolean; invoke: Invoke; open: Sharing['open'];
    /** Plays a shared video. */
    watch?: (id: string) => void;
  } = $props();
  setDisplay(new Display({ language: untrack(() => language) }));
  const client = untrack(() => collectablesClient({ invoke, viewer, current }));
  setSharing({ client, get viewer() { return viewer; }, open: (at, buy) => { if (current()) open?.(at, buy); }, watch: id => { if (current()) watch?.(id); },
    // The Exchange isn't on phones: no `trade`, so an offer's card says where it can be taken.
    offers: untrack(() => async () => {
      if (!current()) throw 'account-changed';
      const page = await invoke<unknown>('market_call', { method: 'GET', path: '/' + boardPath, body: null });
      if (!current()) throw 'account-changed';
      return page;
    }) });
</script>

<div class="phone-pieces">{#if 'video' in piece}<VideoCard id={piece.video}/>{:else if 'offer' in piece}<OfferCard shared={piece}/>{:else}<SharedCard {piece}/>{/if}</div>
