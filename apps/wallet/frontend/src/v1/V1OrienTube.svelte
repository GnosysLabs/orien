<script lang="ts">
  import { onMount, onDestroy, untrack } from 'svelte';
  import { setupRobots } from '../services/robots.ts';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import OrienTube from '../features/orientube/OrienTube.svelte';
  import { FeedMemory } from '../features/community/feed.svelte.ts';
  import { setSharing } from '../features/collectables/share.ts';
  import { findPeople, sendPiece } from './collectables-client.ts';
  import { tubeClient } from './tube-client.ts';
  import type { Invoke } from './crew-client.ts';
  import { lastAnswers } from './last-answers.ts';
  import './phone-collectables.css';

  // The 2.0 OrienTube as its own phone screen over the 1.x wallet.
  let { language, viewer, invoke, current, start, message, profile, close }: {
    language: string; viewer: number; invoke: Invoke; current: () => boolean;
    /** A video shared in a post or chat, played at once. Back returns there. */
    start?: string;
    /** The phone's own chat and profile screens, which take this one's place. */
    message: (person: { id: number; name: string; picture?: string | null }) => void; profile: (name: string) => void;
    close: () => void;
  } = $props();
  const { t } = setDisplay(new Display({ language: untrack(() => language) }));
  onDestroy(setupRobots());
  const client = untrack(() => tubeClient({ invoke, viewer, current: () => current() }));
  const memory = new FeedMemory();
  const last = untrack(() => lastAnswers(viewer));
  setSharing({ client, get viewer() { return viewer; }, send: untrack(() => sendPiece(invoke, current)), people: untrack(() => findPeople(invoke, () => viewer, current)) });
  let page = $state<OrienTube>();
  export function watch(id: string) { void page?.watch(id); }
  export function inside() { return page?.inside() ?? false; }
  export function back() { if (!page?.back()) close(); }
  onMount(() => {
    const timer = setInterval(() => { if (!current()) close(); }, 500);
    return () => clearInterval(timer);
  });
</script>

<div class="v1-shop phone-collectables">
  <OrienTube bind:this={page} phone {viewer} {current} {start} leave={start ? close : undefined} community={client} {memory} {last}
    picture={name => client.picture(name)} {profile}
    message={target => { if ('person' in target && target.person) message(target.person); }}>
    {#snippet menu()}
      <button class="icon back v1-back" aria-label={t('Back')} onclick={back}><ChevronLeft size={16} strokeWidth={2}/></button>
    {/snippet}
  </OrienTube>
</div>
