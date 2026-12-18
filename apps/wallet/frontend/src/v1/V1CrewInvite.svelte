<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import InviteCard from '../features/crew/InviteCard.svelte';
  import type { FeedState } from '../features/community/feed.svelte.ts';
  import { crewClient, type Invoke } from './crew-client.ts';
  import type { CommunityClient, CrewInvite } from '../services/community.ts';

  import './phone-crew-invite.css';

  // A crew invite link in a 1.x chat: desktop's invite card, with Accept, and
  // once in that crew a way to its page.
  let { language, code, viewer, invoke, current, openCrew }: {
    language: string; code: string; viewer?: number | null; invoke: Invoke; current: () => boolean; openCrew?: () => void;
  } = $props();
  const { t } = setDisplay(new Display({ language: untrack(() => language) }));
  let live = true;
  onDestroy(() => { live = false; });
  // The crew the link is for, and the crew the viewer is in: once they match
  // (Accept went through, or they were in it already) the card opens it.
  let invited = $state<string | null>(null);
  let mine = $state<string | null>(null);
  const base = crewClient({
    invoke: (name, args) => invoke(name, args), viewer: untrack(() => viewer ?? null), current: () => current(), live: () => live,
    page: p => mine = p?.crew?.slug ?? null,
  });
  const client: CommunityClient = {
    picture: name => base.picture(name),
    async request(user, request) {
      const result = await base.request(user, request);
      if (request.kind === 'crew_invite') invited = (result as CrewInvite).slug;
      return result;
    },
  };
  // InviteCard reads only the client and who is signed in.
  const you = untrack(() => viewer);
  const f = { client, you: you ? { id: you } : undefined } as unknown as FeedState;
  const member = $derived(!!mine && mine === invited);
  const open = () => { if (member && current()) openCrew?.(); };
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="v1-crew-invite" class:member onclick={e => { if (!(e.target as Element).closest('button')) open(); }}>
  <InviteCard {code} {f}/>
  {#if openCrew && member}
    <button class="open" onclick={open}>{t('Open crew')}<ChevronRight size={15}/></button>
  {/if}
</div>
