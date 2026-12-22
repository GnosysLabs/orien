<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { setupRobots } from '../services/robots.ts';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import Collectables from '../features/collectables/Collectables.svelte';
  import type { Pay } from '../features/collectables/pay.ts';
  import { setSharing } from '../features/collectables/share.ts';
  import { collectablesClient, findPeople, sendPiece } from './collectables-client.ts';
  import type { Invoke } from './crew-client.ts';

  import './phone-collectables.css';

  // The 2.0 Collectables page as its own phone screen over the 1.x wallet. Looking works
  // signed out of the Market only through the gallery; owners, prices, buying and selling
  // need the account the page opened for.
  let { language, viewer, current, invoke, pay, close }: {
    language: string; viewer?: number | null; current: () => boolean; invoke: Invoke; pay: Pay; close: () => void;
  } = $props();
  const { t } = setDisplay(new Display({ language: untrack(() => language) }));
  onDestroy(setupRobots());
  let live = true;
  const client = collectablesClient({ invoke: (name, args) => invoke(name, args), viewer: untrack(() => viewer), current: () => current(), live: () => live });
  setSharing({ client, get viewer() { return viewer; }, send: untrack(() => sendPiece(invoke, current)), people: untrack(() => findPeople(invoke, () => viewer, current)) });
  let page = $state<ReturnType<typeof Collectables>>();
  /** Back (the arrow, or Android's back): an open piece closes first. */
  export function inside() { return page?.inside() ?? false; }
  export function back() { if (page) page.back(); else close(); }

  onMount(() => {
    // The 1.x app switched account, locked or signed out under the page.
    const timer = setInterval(() => { if (!current()) close(); }, 2000);
    return () => { live = false; clearInterval(timer); };
  });
</script>

<div class="v1-shop phone-collectables">
  <Collectables bind:this={page} {client} {viewer} {pay} exit={close}>
    {#snippet menu()}
      <button class="icon back v1-back" aria-label={t('Back')} onclick={back}><ChevronLeft size={16} strokeWidth={2}/></button>
    {/snippet}
  </Collectables>
</div>
