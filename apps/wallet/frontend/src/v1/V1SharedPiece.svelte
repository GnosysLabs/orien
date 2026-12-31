<script lang="ts">
  import { untrack } from 'svelte';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import SharedCard from '../features/collectables/SharedCard.svelte';
  import VideoCard from '../features/orientube/VideoCard.svelte';
  import type { SharedVideo } from '../features/orientube/share.ts';
  import OfferCard from '../features/exchange/OfferCard.svelte';
  import type { OfferRef } from '../features/exchange/share.ts';
  import AppCard from '../features/apps/AppCard.svelte';
  import { marketApps, type SharedApp } from '../features/apps/share.ts';
  import { setSharing, type Piece, type Sharing } from '../features/collectables/share.ts';
  import { collectablesClient } from './collectables-client.ts';
  import type { Invoke } from './crew-client.ts';
  import './phone-pieces.css';

  let { language, piece, viewer, current, invoke, open, watch }: {
    language: string; piece: Piece | SharedVideo | OfferRef | SharedApp; viewer?: number | null; current: () => boolean; invoke: Invoke; open: Sharing['open'];
    /** Plays a shared video. */
    watch?: (id: string) => void;
  } = $props();
  setDisplay(new Display({ language: untrack(() => language) }));
  const client = untrack(() => collectablesClient({ invoke, viewer, current }));
  const ask = untrack(() => async (method: 'GET' | 'POST', path: string, body?: unknown) => {
    if (!current()) throw 'account-changed';
    const page = await invoke<any>('market_call', { method, path, body: body ?? null });
    if (!current()) throw 'account-changed';
    return page;
  });
  setSharing({ client, get viewer() { return viewer; }, open: (at, buy) => { if (current()) open?.(at, buy); }, watch: id => { if (current()) watch?.(id); },
    // The Exchange isn't on phones: no `trade`, so an offer's card says where it can be taken.
    offers: (path: string) => ask('GET', '/' + path),
    // Nor are mini apps: no `openApp`, so an app's card says the same.
    apps: marketApps(ask) });
</script>

<div class="phone-pieces">{#if 'video' in piece}<VideoCard id={piece.video}/>{:else if 'offer' in piece}<OfferCard shared={piece}/>{:else if 'app' in piece}<AppCard id={piece.app}/>{:else}<SharedCard {piece}/>{/if}</div>
