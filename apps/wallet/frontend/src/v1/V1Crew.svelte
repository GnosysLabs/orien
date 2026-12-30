<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import { setupRobots } from '../services/robots.ts';
  import Crew from '../features/crew/Crew.svelte';
  import { crewClient, type Invoke } from './crew-client.ts';
  import { lastAnswers } from './last-answers.ts';

  import './phone-crew.css';

  let { language, viewer, current, invoke, signIn, close, link }: {
    language: string; viewer?: number | null; current: () => boolean;
    invoke: Invoke;
    signIn?: () => void; close: () => void;
    link?: { slug?: string; code?: string };
  } = $props();
  const { t } = setDisplay(new Display({ language: untrack(() => language) }));
  onDestroy(setupRobots());
  let live = true;
  onDestroy(() => { live = false; });
  // Opened again: what Crew showed last, at once, and then what the Market says.
  let opening = untrack(() => !link && lastAnswers(viewer).crew !== undefined);
  const client = crewClient({ invoke: (name, args) => invoke(name, args), viewer: untrack(() => viewer), current: () => current(), live: () => live,
    last: untrack(() => lastAnswers(viewer)), opening: () => opening });
  let crew = $state<ReturnType<typeof Crew>>();
  // A crew link the 1.x app was asked to open: its invite, or the crew itself.
  let pending = $state(untrack(() => link));
  export function follow(next: { slug?: string; code?: string }) { pending = next; }
  /** Back (the arrow, or Android's back): the leaderboard returns to the
   *  crew page it opened over; anywhere else Crew closes. */
  export function inside() { return crew?.inside() ?? false; }
  export function back() { if (!crew?.back()) close(); }
  $effect(() => {
    if (!crew || !pending) return;
    const next = pending;
    pending = undefined;
    untrack(() => crew!.follow(next));
  });

  onMount(() => {
    if (opening) setTimeout(() => { opening = false; if (live) crew?.home(); });
    // The 1.x app switched account, locked or signed out under the page.
    const timer = setInterval(() => { if (!current()) close(); }, 2000);
    return () => clearInterval(timer);
  });
</script>

<div class="v1-shop phone-crew">
  <Crew bind:this={crew} {client} {viewer} {signIn}>
    {#snippet menu()}
      <button class="icon back v1-back" aria-label={t('Back')} onclick={back}><ChevronLeft size={16} strokeWidth={2}/></button>
    {/snippet}
  </Crew>
</div>
