<script lang="ts">
  import { tick } from 'svelte';
  import Search from '@lucide/svelte/icons/search';
  import New from '@lucide/svelte/icons/square-pen';
  import Group from '@lucide/svelte/icons/users-round';
  import BellOff from '@lucide/svelte/icons/bell-off';
  import Official from '@lucide/svelte/icons/badge-check';
  import { personRow } from './model.ts';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import { chatKey, isOrienBot, messageText, type Chat, type Message, type Draft, type Messenger, type Person, type ThreadRow } from '../../services/messages.ts';
  import Avatar from './Avatar.svelte';
  import UserLabel from './UserLabel.svelte';
  import { named } from '../looks/looks.ts';
  import { rests } from '../looks/rest.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import Sign from '../looks/Sign.svelte';

  let { client, items, current, viewer, picture, choose, groupMatch, drafts, unread, translated, muted, profile, create, failure, signIn }: {
    client: Messenger; items: ThreadRow[]; current: string; viewer: number | null;
    picture: Messenger['picture']; choose: (row: ThreadRow, search?: string) => void;
    groupMatch: (row: ThreadRow, query: string) => Message | undefined;
    drafts: Record<string, Draft>; unread: (row: ThreadRow) => boolean; muted: boolean;
    translated: (chat: Chat, message: Message) => string | null | undefined;
    signIn: () => void; profile: (person: Person) => void; create?: () => void; failure: (error: unknown) => void;
  } = $props();
  const { t, settings } = display();
  let query = $state('');
  let creating = $state(false);
  let input: HTMLInputElement;
  let people = $state.raw<Person[]>([]);
  let looking = $state(false);
  let problem = $state(false);
  const tabs = ['All', 'Unread', 'Groups'] as const;
  let filter = $state<(typeof tabs)[number]>('All');
  const term = $derived(query.trim().replace(/^@/, '').toLowerCase());
  const shown = $derived(items.flatMap(item => {
    const group = item.chat.kind === 'group' || item.chat.kind === 'room';
    if ((filter === 'Unread' && !unread(item)) || (filter === 'Groups' && !group)) return [];
    const named = !term || [item.name, item.listing].some(field => field?.toLowerCase().includes(term));
    const hit = term && group ? groupMatch(item, term) : undefined;
    if (!named && !hit && (group || !item.last?.body.toLowerCase().includes(term))) return [];
    return [{ item, hit }];
  }));
  const time = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));
  const date = $derived(new Intl.DateTimeFormat(settings.language, { month: 'short', day: 'numeric' }));

  function when(seconds: number) {
    const value = new Date(seconds * 1000);
    return value.toDateString() === new Date().toDateString() ? time.format(value) : date.format(value);
  }
  export function search() { input.focus(); input.select(); }
  export function escape() {
    if (!creating && !query && filter === 'All') return false;
    creating = false;
    filter = 'All';
    query = '';
    return true;
  }
  function start() {
    creating = !creating;
    query = '';
    filter = 'All';
    void tick().then(search);
  }
  function pick(person: Person) {
    escape();
    choose(personRow(items, person));
  }

  $effect(() => {
    const account = viewer;
    const name = term;
    people = [];
    problem = false;
    looking = false;
    if (!creating || !account || !/^[a-z0-9_]{0,20}$/.test(name)) return;
    looking = true;
    let stopped = false;
    const timer = setTimeout(async () => {
      try {
        const result = await client.people(account, name);
        if (!stopped) people = result.people.filter(p => p.id !== account);
      } catch (error) {
        if (stopped) return;
        if (error === 'signed-out' || error === 'account-changed' || error === 'locked') failure(error);
        else problem = true;
      } finally {
        if (!stopped) looking = false;
      }
    }, 320);
    return () => { stopped = true; clearTimeout(timer); };
  });
</script>

<section aria-label={t('Messages')} class:larger={settings.chatText > 1}>
  <div class="search">
    <div class="field">
      <Search size={14}/>
      <input bind:this={input} bind:value={query} aria-label={t(creating ? 'Find members' : 'Search')}
        placeholder={t(creating ? 'Find members' : 'Search')} autocomplete="off" spellcheck="false"/>
      {#if query}<button class="icon" aria-label={t('Clear')} onclick={() => { query = ''; input.focus(); }}><X size={13}/></button>{/if}
    </div>
    {#if viewer}
      {#if create && !creating}
        <button class="icon" title={t('New group')} aria-label={t('New group')} onclick={create}><Group size={16}/></button>
      {/if}
      <button class="icon" aria-label={t(creating ? 'Close' : 'New message')} title={t(creating ? 'Close' : 'New message')} onclick={start}>
        {#if creating}<X size={16}/>{:else}<New size={16}/>{/if}
      </button>
    {/if}
  </div>
  {#if creating}
    <h2>{t('New message')}</h2>
    <div class="list">
      {#each people as person (person.id)}
        {@const look = lookOf(person)}
        <button class="row" onclick={() => pick(person)}><Avatar name={person.name} id={person.id} file={person.picture} {look} load={picture}/><span class="who"><strong use:named={look}>{person.name}</strong><Sign {look} size={14}/></span></button>
      {:else}
        <p class="empty">{t(looking ? 'Loading…' : problem ? 'Not available' : !term ? 'Find members' : 'No results')}</p>
      {/each}
    </div>
  {:else}
    {#if viewer}
      <div class="tabs chip-row">{#each tabs as tab}
        <button class="ui-chip" aria-pressed={filter === tab} onclick={() => filter = tab}>{t(tab)}</button>
      {/each}</div>
    {/if}
    <div class="list">
      {#each shown as { item, hit } (chatKey(item.chat))}
        {@const key = chatKey(item.chat)}
        {@const preview = hit ?? item.last}
        {@const updated = hit?.created ?? item.updated}
        {@const draft = drafts[key]?.body.trim()}
        {@const look = item.peer ? lookOf({ id: item.peer, name: item.name, look: item.look }) : undefined}
        {@const official = item.chat.kind === 'direct' && isOrienBot(item.name)}
        <div class="chat" use:rests>
          {#if item.peer && !item.blocked}
            <button class="face" aria-label={'@' + item.name} data-mp-name={official ? undefined : item.name} data-mp-id={official ? undefined : item.peer} onclick={() => profile({ id: item.peer!, name: item.name, picture: item.picture, bot: official || undefined })}>
              <Avatar name={item.name} file={item.picture} {look} load={picture} size={36}/>
            </button>
          {/if}
          <button class="row" class:offset={item.peer && !item.blocked} aria-current={key === current ? 'true' : undefined} onclick={() => choose(item, hit ? term : undefined)}>
          {#if !item.peer || item.blocked}<Avatar name={item.name} kind={item.chat.kind} file={item.picture} look={look ?? null} load={picture} size={36} pet={item.pet} crew={item.crew} faces={item.faces}/>{/if}
          <span class="info">
            <span><span class="who"><strong use:named={look} class:egg={item.chat.kind === 'pet' && !item.pet?.name}>{item.name}</strong>{#if official}<span class="official" title={t('Official')} aria-label={t('Official')} role="img"><Official size={14}/></span>{:else}<Sign {look} size={14}/>{/if}</span>{#if muted && item.chat.kind === 'room'}<BellOff size={12}/>{/if}{#if updated}<time>{when(updated)}</time>{/if}</span>
            {#if item.listing}<small>{item.listing}</small>{/if}
            <span>
              {#if draft && key !== current && !hit}
                <small><New size={11}/> {draft}</small>
              {:else if preview}
                <small class="preview">
                  {#if preview.author && !preview.mine && item.chat.kind !== 'direct'}
                    <UserLabel person={preview.author} load={picture} size={15}/>
                    <span aria-hidden="true">·</span>
                  {/if}
                  <span class="excerpt">{translated(item.chat, preview) || messageText(preview, t)}</span>
                </small>
              {:else}
                <small>{t(item.chat.kind === 'room' ? 'Public' : item.chat.kind === 'announcements' ? 'No announcements yet.' : item.chat.kind === 'pet' ? item.pet?.name ? 'Say hi.' : 'Your own AI friend' : 'Message')}</small>
              {/if}
              {#if unread(item)}<i aria-label={t('Unread')}></i>{/if}
            </span>
          </span>
          </button>
        </div>
      {:else}<p class="empty">{t('No results')}</p>{/each}
      {#if viewer && items.length === 1 && filter === 'All' && !term}
        <p class="empty">{t('Nothing here yet.')}<button class="action" onclick={start}>{t('New message')}</button></p>
      {:else if !viewer && !term}
        <p class="empty sign-in">
          <span>Sign in to Orien Network to open private chats.</span>
          <button class="action" onclick={signIn}>{t('Sign in')}</button>
        </p>
      {/if}
    </div>
  {/if}
</section>

<style>
  section { min-width: 0; min-height: 0; border-right: 1px solid var(--stroke); display: flex; flex-direction: column; background: var(--panel); }
  .search, .field, .tabs, .row, .info > span { display: flex; align-items: center; gap: 9px; }
  .search { padding: 16px 12px 12px 16px; }
  .field { min-height: 33px; color: var(--dim); border: 1px solid var(--stroke); border-radius: 7px; flex: 1; min-width: 0; padding: 0 4px 0 10px; }
  .field:focus-within { border-color: var(--accent); }
  input, input:focus-visible { min-width: 0; flex: 1; color: var(--ink); font-size: calc(12.5px * var(--chat-text, 1)); outline: none; }
  .tabs, h2 { padding: 0 17px 8px; gap: 4px; }
  h2 { color: var(--dim); font-size: calc(12px * var(--chat-text, 1)); font-weight: 500; }
  .sign-in span { max-width: 25ch; text-align: center; text-wrap: balance; }
  .list { overflow: hidden auto; padding: 2px 9px 12px; }
  .row { gap: 11px; width: 100%; padding: 13px 10px; border-radius: 7px; text-align: left; margin-bottom: 2px; }
  .chat { position: relative; }
  .face { position: absolute; top: calc(50% - 19px); left: 10px; border-radius: 50%; }
  .row.offset { padding-left: 57px; min-height: 62px; }
  .row:hover { background: var(--surface); }
  .row[aria-current] { background: var(--selected); }
  .row[aria-current] :global(span.face:not(.room, .pet)) { background: var(--surface); }
  .row[aria-current] :global(.group > .badge) { background: var(--surface); }
  .info { min-width: 0; flex: 1; }
  .info > span { justify-content: space-between; gap: 5px; }
  /* Larger words: the time goes under a name that needs the whole line, so the name isn't shrunk for it. */
  .larger .info > span:first-child { flex-wrap: wrap; row-gap: 0; }
  .larger .tabs { flex-wrap: wrap; }
  :global(.orien:not(.phone)) .larger .tabs :global(button.ui-chip) { font-size: calc(12px * min(var(--chat-text, 1), 1.4)); min-height: calc(26px * min(var(--chat-text, 1), 1.4)); }
  .info > span + span { margin-top: 4px; }
  strong, small { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* Let the avatar frame and name glow paint outside the line. Only text truncates. */
  /* The whole line, however short the message: the name's share is a share of this, and a preview
     only as wide as its words squeezes the name after a short one ("m"). */
  small.preview { display: flex; flex: 1; align-items: center; min-width: 0; gap: 4px; overflow: visible; }
  .preview :global(.user) { flex: none; max-width: 60%; }
  .excerpt { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  strong { font-size: calc(13px * var(--chat-text, 1)); font-weight: 520; }
  /* "Adopt an Orien": the egg's colours, until it hatches. */
  strong.egg { background: linear-gradient(90deg, #ffe2a8, #ffb3e1, #b9a8ff, #8ff0ff); -webkit-background-clip: text; background-clip: text; color: transparent; }
  /* The name truncates; its star sign stays beside it. */
  /* A bought font or size, and a name shrunk to fit, are in em of this. */
  .who { display: flex; align-items: center; min-width: 0; flex: 0 1 auto; font-size: calc(14px * var(--chat-text, 1)); }
  .row > .who { flex: 1; }
  .official { display: grid; flex: none; margin-inline-start: 4px; color: var(--accent); }
  time, small { font-size: calc(12px * var(--chat-text, 1)); color: var(--dim); }
  small :global(svg) { display: inline; vertical-align: -1px; }
  time { font-size: calc(11px * var(--chat-text, 1)); flex: none; }
  i { flex: none; width: 7px; height: 7px; border-radius: 50%; background: var(--accent); }
  /* iPhone: 16 pt margins and filter chips tall enough to tap. */
  :global(.phone) .search { padding: 12px 6px 10px 16px; gap: 2px; }
  :global(.phone) .field { min-height: 38px; border-radius: 10px; margin-right: 4px; }
  :global(.phone) .tabs, :global(.phone) h2 { padding: 0 16px 8px; gap: 8px; }
  :global(.phone) .list { padding: 2px 6px 12px; }
  :global(.phone) .row { padding-top: 12px; padding-bottom: 12px; }
  /* iPhone: the list is the whole screen, so no divider on its edge. */
  :global(.phone) section { border-right: 0; }
</style>
