<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import MessageCircle from '@lucide/svelte/icons/message-circle';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import { setupRobots } from '../services/robots.ts';
  import Crew from '../features/crew/Crew.svelte';
  import type { CommunityClient, CommunityRequest, CrewPage, Results } from '../services/community.ts';

  import './phone-crew.css';

  let { language, viewer, current, invoke, signIn, openChat, close }: {
    language: string; viewer?: number | null; current: () => boolean;
    invoke: <T>(name: string, args?: Record<string, unknown>) => Promise<T>;
    signIn?: () => void; openChat?: (group: number) => void; close: () => void;
  } = $props();
  const { t } = setDisplay(new Display({ language: untrack(() => language) }));
  onDestroy(setupRobots());
  let live = true;
  onDestroy(() => { live = false; });
  // The crew's chat group, from the last crew page the Market sent. On the
  // phone Crew has no Messenger of its own, so the chat opens in 1.x's Messages.
  let group = $state<number | null>(null);

  function guard() {
    if (!live || !current()) throw 'account-changed';
  }

  /** The 1.x app's market_call fails with the Market's own words (board.rs
   *  `call`, capitalised and with a full stop) or its own sentences. Turn them
   *  into the codes desktop's community.rs gives, so Crew shows the same text. */
  function refusal(error: unknown, write: boolean): string {
    const said = String(error ?? '').replace(/[‘’]/g, "'");
    const reason = said.toLowerCase();
    if (/^signin:|sign in|signed-out/.test(reason)) return 'signed-out';
    if (reason === 'account-changed') return 'account-changed';
    if (reason.includes("can't be reached") || reason.includes("couldn't do that just now") || reason.includes("can't read")) {
      return write ? 'unconfirmed' : 'unavailable';
    }
    if (reason.includes('is full: no seats left')) return 'crew-full';
    if (reason.includes('is private: it takes new members')) return 'crew-private';
    if (reason.includes('you can join or start another crew in')) return 'crew-wait';
    if (reason.includes("there's already a crew called")) return 'crew-taken';
    if (reason.includes("a crew's name")) return 'crew-name';
    if (reason.includes("invite link isn't for a crew") || reason.includes('paste the whole invite link')) return 'crew-link';
    if (reason.includes('your own invite link')) return 'crew-own-link';
    if (reason.includes('leave it first')) return 'crew-in-one';
    if (reason.includes('verify a wallet first')) return 'crew-verify';
    if (reason.includes("crew's captains") || reason.includes("a captain can't") || reason.includes('at least one captain')) return 'crew-captain';
    if (reason.includes('comes at level')) return 'crew-level';
    if (/^not found\b/.test(reason)) return 'not-found';
    if (reason.includes('too many requests')) return 'slow-down';
    if (reason.includes('cannot be posted, because it looks like')) return 'moderated';
    if (reason.includes('recovery')) return 'recovery';
    if (reason.includes('blocked')) return 'blocked';
    if (reason.includes('limit') || reason.includes('today')) return 'slow-down';
    return said ? 'refused' : (write ? 'unconfirmed' : 'unavailable');
  }

  async function market<T>(method: string, path: string, body: unknown = null): Promise<T> {
    guard();
    const write = method !== 'GET';
    let result: T;
    try { result = await invoke<T>('market_call', { method, path, body }); }
    catch (e) { throw refusal(e, write); }
    guard();
    return result;
  }
  // board.rs takes a search term only URL-encoded, with !'()* escaped too.
  const encode = (text: string) => encodeURIComponent(text).replace(/[!'()*]/g, c => '%' + c.charCodeAt(0).toString(16).toUpperCase());

  function route(request: CommunityRequest): [string, string, unknown?] {
    switch (request.kind) {
      case 'crew': return ['GET', '/me/crew'];
      case 'crews': {
        const term = request.term.trim();
        // community.rs: at most 40 characters and no control characters.
        if ([...term].length > 40 || /\p{Cc}/u.test(term)) throw 'invalid';
        return ['GET', term ? '/crews?q=' + encode(term) : '/crews'];
      }
      case 'crew_invite':
        if (!/^[0-9a-f]{8}$/i.test(request.code)) throw 'crew-link';
        return ['GET', '/crews/invite/' + request.code];
      case 'crew_start': {
        const { name, motto, emblem, colour, public: open } = request;
        return ['POST', '/crews', { name, motto, emblem, colour: colour ?? null, public: open }];
      }
      case 'crew_join':
        if (!request.code && !request.crew) throw 'invalid';
        if (request.code && !/^[0-9a-f]{8}$/i.test(request.code)) throw 'crew-link';
        return ['POST', '/crews/join', { code: request.code ?? null, crew: request.crew ?? null }];
      case 'crew_edit': {
        const { name, motto, emblem, public: open, tag, colour } = request;
        return ['PUT', '/me/crew', { name: name ?? null, motto: motto ?? null, emblem: emblem ?? null, public: open ?? null, tag: tag ?? null, colour: colour ?? null }];
      }
      case 'crew_leave': return ['POST', '/me/crew/leave', {}];
      case 'crew_member':
        if (!Number.isSafeInteger(request.id) || request.id < 1) throw 'invalid';
        if (request.remove) return ['DELETE', '/me/crew/members/' + request.id];
        if (request.captain === undefined) throw 'invalid';
        return ['PUT', '/me/crew/members/' + request.id, { captain: request.captain }];
      case 'rays': return ['GET', '/me/rays'];
      default: throw 'unavailable';
    }
  }

  const client: CommunityClient = {
    async picture(name) {
      guard();
      const data = await invoke<string | null>('market_image', { name });
      guard();
      return data ?? '';
    },
    async request<R extends CommunityRequest>(user: number | null, request: R): Promise<Results[R['kind']]> {
      guard();
      // Only the account this page opened for; reads of public crews may go signed out.
      if (user !== null && user !== viewer) throw 'account-changed';
      const [method, path, body] = route(request);
      const reads = request.kind === 'crew' || request.kind === 'crews' || request.kind === 'crew_invite';
      if (!reads && (user === null || !viewer)) throw 'signed-out';
      const result = await market<Results[R['kind']]>(method, path, body ?? null);
      if (request.kind.startsWith('crew') && request.kind !== 'crews' && request.kind !== 'crew_invite') {
        group = (result as CrewPage | null)?.crew?.group ?? null;
      }
      return result;
    },
  };

  onMount(() => {
    // The 1.x app switched account, locked or signed out under the page.
    const timer = setInterval(() => { if (!current()) close(); }, 2000);
    return () => clearInterval(timer);
  });
</script>

<div class="v1-shop phone-crew">
  <Crew {client} {viewer} {signIn} openChat={g => { if (current()) { close(); openChat?.(g); } }}>
    {#snippet menu()}
      <button class="icon back" aria-label={t('Back')} title={t('Back')} onclick={close}><ArrowLeft size={21}/></button>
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
