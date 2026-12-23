<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import { onMount } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem as problemText, type CrewInvite } from '../../services/community.ts';
  import type { FeedState } from '../community/feed.svelte.ts';
  import Emblem from './Emblem.svelte';

  // A crew invite link sent in a chat: the crew, and Accept to join it there.
  let { code, f }: { code: string; f: FeedState } = $props();
  const { t, format } = display();
  let crew = $state<CrewInvite | null>(null);
  let gone = $state(false);
  let mine = $state<string | null>(null);
  // Accept waits until we know which crew the viewer is in, so it never
  // shows and then turns into "In a crew".
  let checked = $state(false);
  let busy = $state(false);
  let problem = $state('');
  const viewer = $derived(f.you?.id ?? null);
  const yours = $derived(!!crew && viewer !== null && crew.inviter.id === viewer);
  const member = $derived(!!crew && mine === crew.slug);
  // An account is in one crew at a time: someone already in another can't accept.
  const elsewhere = $derived(!!crew && mine !== null && mine !== crew.slug);

  onMount(() => {
    f.client.request(viewer, { kind: 'crew_invite', code }).then(found => crew = found).catch(() => gone = true);
    if (viewer !== null) f.client.request(viewer, { kind: 'crew' }).then(page => mine = page.crew?.slug ?? null).catch(() => {}).finally(() => checked = true);
  });

  async function accept() {
    if (busy || viewer === null) return;
    busy = true; problem = '';
    try { mine = (await f.client.request(viewer, { kind: 'crew_join', code })).crew?.slug ?? null; }
    catch (e) { problem = t(problemText(e)); }
    finally { busy = false; }
  }
</script>

{#if crew}
  <div class="invite">
    <Emblem emblem={crew.emblem} colour={crew.colour} size={44} animated={crew.animated}/>
    <div class="words">
      <small>{t('Crew invite')}</small>
      <b>{crew.name}</b>
      <small>{format('Level {0}', crew.level)} · {format('{0} of {1} seats', crew.members, crew.seats)}</small>
    </div>
    {#if member}
      <span class="done"><Check size={14}/>{t('You’re in this crew')}</span>
    {:else if !yours && viewer !== null && checked}
      {#if elsewhere}
        <button class="accept taken" aria-disabled="true" title={t('You’re already in a crew. Leave it first.')}>{t('In a crew')}</button>
      {:else}
        <button class="accept" disabled={busy || crew.full} onclick={accept}>{crew.full ? t('Full') : t('Accept')}</button>
      {/if}
    {/if}
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  </div>
{:else if gone}
  <div class="invite"><small>{t('That invite link isn’t for a crew any more. Ask for a new one.')}</small></div>
{/if}

<style>
  /* Nothing on the card is ever cut. When the words don't fit beside Accept (or
     "You're in this crew"), that moves under them; when they don't fit at all,
     they wrap. */
  .invite { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; width: min(400px, 100%); margin-top: 6px; padding: 12px 14px; border: 1px solid var(--stroke); border-radius: 14px;
    background: linear-gradient(135deg, #17132a, #0d0c12); }
  .words { flex: 1 1 auto; min-width: 0; max-width: calc(100% - 56px); }
  .words b { display: block; font-size: calc(15px * var(--chat-text, 1)); font-weight: 650; color: var(--ink); overflow-wrap: anywhere; }
  small { display: block; font-size: calc(12px * var(--chat-text, 1)); color: var(--dim); overflow-wrap: anywhere; }
  .done { display: flex; align-items: center; gap: 5px; margin-left: auto; font-size: calc(12.5px * var(--chat-text, 1)); color: #8fe0b0; }
  .done :global(svg) { flex: none; }
  .accept { margin-left: auto; padding: 8px 16px; border-radius: 9px; background: var(--ink); color: #0b0b0f; font-weight: 600; font-size: calc(13px * var(--chat-text, 1)); white-space: nowrap; }
  .accept:disabled { opacity: .5; }
  .accept.taken { background: rgba(255, 255, 255, .08); color: var(--dim); cursor: default; }
  .problem { flex-basis: 100%; margin: 0; font-size: calc(12px * var(--chat-text, 1)); color: #f3a0a0; }
</style>
