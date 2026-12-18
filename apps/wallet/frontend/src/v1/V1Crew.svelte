<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import MessageCircle from '@lucide/svelte/icons/message-circle';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import { setupRobots } from '../services/robots.ts';
  import Crew from '../features/crew/Crew.svelte';
  import { crewClient, type Invoke } from './crew-client.ts';

  import './phone-crew.css';

  let { language, viewer, current, invoke, signIn, openChat, close, link }: {
    language: string; viewer?: number | null; current: () => boolean;
    invoke: Invoke;
    signIn?: () => void; openChat?: (group: number) => void; close: () => void;
    link?: { slug?: string; code?: string };
  } = $props();
  const { t } = setDisplay(new Display({ language: untrack(() => language) }));
  onDestroy(setupRobots());
  let live = true;
  onDestroy(() => { live = false; });
  // The crew's chat group, from the last crew page the Market sent. On the
  // phone Crew has no Messenger of its own, so the chat opens in 1.x's Messages.
  let group = $state<number | null>(null);

  const client = crewClient({ invoke: (name, args) => invoke(name, args), viewer: untrack(() => viewer), current: () => current(), live: () => live, page: p => group = p?.crew?.group ?? null });
  let crew = $state<ReturnType<typeof Crew>>();
  // A crew link the 1.x app was asked to open: its invite, or the crew itself.
  let pending = $state(untrack(() => link));
  export function follow(next: { slug?: string; code?: string }) { pending = next; }
  /** Back (the arrow, or Android's back): the leaderboard returns to the
   *  crew page it opened over; anywhere else Crew closes. */
  export function back() { if (!crew?.back()) close(); }
  $effect(() => {
    if (!crew || !pending) return;
    const next = pending;
    pending = undefined;
    untrack(() => crew!.follow(next));
  });

  onMount(() => {
    // The 1.x app switched account, locked or signed out under the page.
    const timer = setInterval(() => { if (!current()) close(); }, 2000);
    return () => clearInterval(timer);
  });
</script>

<div class="v1-shop phone-crew">
  <Crew bind:this={crew} {client} {viewer} {signIn} openChat={g => { if (current()) { close(); openChat?.(g); } }}>
    {#snippet menu()}
      <button class="icon back" aria-label={t('Back')} title={t('Back')} onclick={back}><ArrowLeft size={21}/></button>
    {/snippet}
    {#snippet banner()}
      {#if group && openChat}
        {@const id = group}
        <button class="icon chat" aria-label={t('Open crew chat')} title={t('Open crew chat')}
          onclick={() => { if (current()) { close(); openChat(id); } }}><MessageCircle size={20}/></button>
      {/if}
    {/snippet}
  </Crew>
</div>
