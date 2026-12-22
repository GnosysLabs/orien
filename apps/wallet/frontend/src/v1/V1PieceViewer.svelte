<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import type { CollectableRow } from '../services/community.ts';
  import Viewer from '../features/collectables/Viewer.svelte';
  import type { Pay } from '../features/collectables/pay.ts';
  import { setSharing } from '../features/collectables/share.ts';
  import { setupRobots } from '../services/robots.ts';
  import { collectablesClient, findPeople, sendPiece } from './collectables-client.ts';
  import type { Invoke } from './crew-client.ts';

  import './phone-pieces.css';

  // The large collectable over a phone profile: the clip, its owner and price, buying
  // with this phone's wallet. Closing it removes it.
  let { language, list, index, buy, viewer, current, invoke, pay, close }: {
    language: string; list: { collection: string; n: number }[]; index: number; buy?: CollectableRow; viewer?: number | null;
    current: () => boolean; invoke: Invoke; pay?: Pay; close: () => void;
  } = $props();
  setDisplay(new Display({ language: untrack(() => language) }));
  // The faces to pick from when a piece is sent in a direct message.
  onDestroy(setupRobots());
  const client = collectablesClient({ invoke: (name, args) => invoke(name, args), viewer: untrack(() => viewer), current: () => current(), live: () => true });
  setSharing({ client, get viewer() { return viewer; }, send: untrack(() => sendPiece(invoke, current)), people: untrack(() => findPeople(invoke, () => viewer, current)) });
  let at = $state<number | undefined>(untrack(() => index));
  $effect(() => { if (at === undefined) close(); });
  /** Android's back closes it. */
  export function back() { at = undefined; }
</script>

<div class="phone-pieces">
  <Viewer {buy} {list} bind:index={at} {client} {viewer} {pay}/>
</div>
