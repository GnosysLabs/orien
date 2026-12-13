<script lang="ts">
  import { useWalletSettings } from '../settings/navigation.ts';
  import { onMount, tick } from 'svelte';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import Reply from '@lucide/svelte/icons/reply';
  import More from '@lucide/svelte/icons/ellipsis';
  import Back from '@lucide/svelte/icons/chevron-left';
  import Bell from '@lucide/svelte/icons/bell';
  import BellOff from '@lucide/svelte/icons/bell-off';
  import Down from '@lucide/svelte/icons/arrow-down';
  import { display } from '../../preferences.svelte.ts';
  import { problem, resetEdit, type Panel } from './model.ts';
  import { messageText, type Act, type Chat, type Envelope, type Draft, type Message, type Messenger, type Thread, type ThreadRow } from '../../services/messages.ts';
  import Avatar from './Avatar.svelte';
  import Composer from './Composer.svelte';
  import Content from './Content.svelte';
  import Wins from './Wins.svelte';
  import { emojiCount } from './model.ts';

  let { active, viewer, page, picture, loadingOlder, older, draft = $bindable(), send,
    muted, mute, back, open, narrow, thinking, client, act, reload, translated }: {
    thinking: boolean; muted: boolean; mute: () => void; back: () => void; narrow: boolean; client: Messenger; act: Act;
    reload: (id?: number) => Promise<void>; open: (panel: Panel) => void;
    translated: (chat: Chat, message: Message) => string | null | undefined;
    active: ThreadRow; viewer: number | null; page: Thread; picture: Messenger['picture'];
    loadingOlder: boolean; older: () => void; draft: Draft; send: () => void;
  } = $props();
  const manageWallets = useWalletSettings();
  const { t, settings } = display();
  const room = $derived(active.chat.kind === 'room');
  const group = $derived(active.chat.kind === 'group');
  const allowed = $derived(!!viewer && !active.blocked && !page.conversation?.blocked &&
    (!room || (!!page.you?.verified && !page.you.banned)));
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));
  const calendar = $derived(new Intl.DateTimeFormat(settings.language, { weekday: 'short', month: 'short', day: 'numeric', year: 'numeric' }));
  let composer = $state<Composer>();
  let issue = $state('');
  let due = $state(false);
  let available = $state.raw<Envelope[]>([]);
  let reacting = $state(false);
  const typing = $derived(Array.isArray(page.typing) ? page.typing.filter(p => p.id !== viewer).map(p => p.name).join(', ') :
    page.typing ? active.name : '');
  onMount(() => {
    if (!viewer || !room) return;
    const check = () => {
      if (document.hidden) return;
      void act({ kind: 'envelopes' }).then(result => available = result.envelopes).catch(() => {});
      if (allowed) void act({ kind: 'wheel' }).then(result => due = result.can_spin).catch(() => {});
    };
    check();
    const timer = setInterval(check, 30_000);
    return () => clearInterval(timer);
  });
  let searchInput = $state<HTMLInputElement>();
  let log = $state<HTMLDivElement>();
  let finding = $state(false);
  let term = $state('');
  let pinned = $state(true);
  let shown = $state(100);
  const query = $derived(term.trim().toLowerCase());
  const mine = (message: Message) => message.mine ?? (!!viewer && message.sender === viewer);
  const author = (message: Message) => mine(message) ? t('You') : message.author?.name ?? active.name;
  const results = $derived(query ? page.messages.filter(m =>
    [author(m), messageText(m, t), m.reply_to?.body].some(s => s?.toLowerCase().includes(query))) : page.messages);
  const visible = $derived(results.slice(-shown));
  // Wheel wins in a row, with no chat between, share one card.
  const entries = $derived.by(() => {
    const out: { id: number; message?: Message; run?: Message[]; prior?: Message; date: string; newDay: boolean }[] = [];
    let before: Message | undefined;
    for (const message of visible) {
      const date = day(message.created), newDay = !before || date !== day(before.created);
      const tail = out.at(-1);
      if (message.wheel && tail?.run && !newDay) tail.run.push(message);
      else if (message.wheel) out.push({ id: message.id, run: [message], date, newDay });
      else out.push({ id: message.id, message, prior: tail?.message, date, newDay });
      before = message;
    }
    return out;
  });

  export function focus() { composer?.focus(); }
  export async function find() {
    finding = true;
    await tick();
    searchInput?.focus();
    searchInput?.select();
  }
  function closeSearch() {
    term = '';
    finding = false;
  }
  export function escape() {
    if (finding) closeSearch();
    else return composer?.escape() ?? false;
    return true;
  }

  function reply(message: Message) {
    if (draft.sending) return;
    resetEdit(draft);
    draft.reply = { id: message.id, author: author(message), body: messageText(message, t) };
    composer?.focus();
  }

  async function react(id: number, emoji: string) {
    if (reacting) return;
    reacting = true;
    issue = '';
    try {
      await act({ kind: 'react', chat: active.chat, id, emoji });
      await reload(id);
    } catch (error) { issue = problem(error); }
    finally { reacting = false; }
  }

  export async function jump(id: number) {
    const index = page.messages.findIndex(m => m.id === id);
    if (index === -1) { issue = 'This message is outside the loaded history.'; return; }
    closeSearch();
    shown = Math.max(shown, page.messages.length - index);
    await tick();
    const row = log?.querySelector('[data-id="' + id + '"]');
    row?.scrollIntoView({ block: 'center' });
    row?.animate([{ background: 'var(--selected)' }, { background: 'transparent' }], 1300);
  }
  function details() {
    if (room) open({ kind: 'here' });
    else if (group) open({ kind: 'members' });
    else if (active.peer) open({ kind: 'profile', person: { name: active.name, id: active.peer, picture: active.picture } });
  }

  function bottom() {
    if (log) log.scrollTop = log.scrollHeight;
  }
  let first: number | undefined;
  let previousQuery = '';
  $effect.pre(() => {
    const box = log;
    if (!box) return;
    const oldest = visible[0]?.id;
    const prepend = first !== undefined && oldest !== undefined && oldest < first && query === previousQuery;
    const reset = first === undefined || previousQuery !== query;
    first = oldest;
    previousQuery = query;
    const top = box.scrollTop;
    const height = box.scrollHeight;
    const stick = height - top - box.clientHeight < 64;
    void tick().then(() => {
      if (!box.isConnected) return;
      if (prepend) box.scrollTop = top + box.scrollHeight - height;
      else if (reset || stick) bottom();
    });
  });
  // Photos, GIFs and avatars load after the first paint and make the list
  // taller. Opening a chat stays glued to the newest message through that,
  // and so does a chat already at the bottom; scrolling up lets go.
  $effect(() => {
    const box = log;
    if (!box) return;
    const opened = Date.now();
    let frame = 0, released = false;
    const settle = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => { if (!released && Date.now() - opened < 1500 || pinned) bottom(); });
    };
    const lift = () => { released = true; };
    box.addEventListener('load', settle, true);
    box.addEventListener('wheel', lift, { passive: true });
    box.addEventListener('touchmove', lift, { passive: true });
    const watch = new MutationObserver(settle);
    watch.observe(box, { childList: true, subtree: true });
    settle();
    return () => {
      cancelAnimationFrame(frame); watch.disconnect();
      box.removeEventListener('load', settle, true);
      box.removeEventListener('wheel', lift);
      box.removeEventListener('touchmove', lift);
    };
  });
  function day(seconds: number) {
    const date = new Date(seconds * 1000);
    const now = new Date();
    if (date.toDateString() === now.toDateString()) return t('Today');
    now.setDate(now.getDate() - 1);
    return date.toDateString() === now.toDateString() ? t('Yesterday') : calendar.format(date);
  }
</script>

{#snippet timestamp(message: Message)}
  <time datetime={new Date(message.created * 1000).toISOString()}>
    {message.edited ? t('Edited') + ' · ' : ''}{clock.format(message.created * 1000)}
  </time>
{/snippet}

<section aria-label={active.name}>
  <div class="heading">
    {#if narrow}<button class="icon" aria-label={t('Back')} onclick={back}><Back size={17}/></button>{/if}
    <button class="who" onclick={details}>
      <Avatar name={active.name} kind={active.chat.kind} file={active.picture} load={picture}/>
      <span>
        <strong>{page.group?.name ?? active.name}</strong>
        <small>{room ? t('Public') + ' · ' + (page.here?.count ? page.here.count + ' here' : 'Orien Network') : group
          ? (page.group?.count ?? active.count) + ' ' + t('Members').toLocaleLowerCase(settings.language)
          : active.listing || t('Direct message')}</small>
      </span>
    </button>
    {#if room}
      {@const label = t(muted ? 'Unmute the group chat' : 'Mute the group chat')}
      <button class="icon" title={label} aria-label={label} onclick={mute}>
        {#if muted}<BellOff size={16}/>{:else}<Bell size={16}/>{/if}
      </button>
      {#if page.you?.moderator}<button class="action" onclick={() => open({ kind: 'bans' })}>{t('Banned')}</button>{/if}
    {:else if active.chat.kind === 'direct'}
      <button class="icon" aria-label={t('More')} title={t('More')} onclick={() => open({ kind: 'details' })}><More size={17}/></button>
    {/if}
    <button class="icon" aria-label={t('Search messages')} title={t('Search messages')} aria-pressed={finding}
      onclick={() => finding ? closeSearch() : find()}><Search size={16}/></button>
  </div>
  {#if room && available[0]}
    <button class="notice" onclick={() => { const next = available[0]!; available = available.slice(1); open({ kind: 'envelope', id: next.id }); }}>
      🧧 {t('Red envelope')} · {available[0].sender.name} · {available.length} available
    </button>
  {:else if page.conversation?.listing}
    <div class="notice">
      <button onclick={() => open({ kind: 'details' })}>{page.conversation.buying ? 'Seller' : 'Buyer'} · {active.listing}</button>
    </div>
  {/if}
  {#if finding}
    <div class="find">
      <Search size={14}/>
      <input bind:this={searchInput} bind:value={term} aria-label={t('Search messages')} placeholder={t('Search messages')} autocomplete="off" spellcheck="false"/>
      {#if query}<span>{results.length}</span>{/if}
      <button class="icon" aria-label={t('Close')} onclick={closeSearch}><X size={14}/></button>
    </div>
  {/if}
  <div class="transcript" bind:this={log} role="log" aria-label={active.name}
    onscroll={e => { const box = e.currentTarget; pinned = box.scrollHeight - box.scrollTop - box.clientHeight < 64; }}>
    {#if shown < results.length || page.more}
      <button class="action more" disabled={loadingOlder}
        onclick={() => { if (shown < results.length) shown += 100; else { shown += 60; older(); } }}>
        {t(loadingOlder ? 'Loading…' : 'Show more')}
      </button>
    {/if}
    {#each entries as entry (entry.id)}
      {#if entry.newDay}<div class="day">{entry.date}</div>{/if}
      {#if entry.run}
        <Wins run={entry.run} {picture} {open}/>
      {:else if entry.message}
      {@const message = entry.message}
      {@const prior = entry.prior}
      {@const own = mine(message)}
      {@const big = !message.reply_to && (!message.kind || message.kind === 'text') && !message.envelope && !message.wheel && !message.rays && !message.post && !message.pictures?.length && !message.gif ? emojiCount(message.body) : 0}
      {@const same = !entry.newDay && prior && prior.kind !== 'system' && author(prior) === author(message) && message.created - prior.created < 180}
      {@const hasByline = !own && (room || group)}
      {#if message.kind === 'system'}
        <p class="system">{message.body}</p>
      {:else}
        <article data-id={message.id} class:own class:same class:named={message.mentions?.some(person => person.id === viewer)}>
          {#if hasByline}
            <div class="face">{#if !same && message.author}
              {@const person = message.author}
              <button disabled={person.bot} aria-label={person.name} onclick={() => open({ kind: 'profile', person })}>
                <Avatar name={person.name} kind={person.bot ? 'room' : 'direct'} file={person.picture} size={28} load={picture}/>
              </button>
            {/if}</div>
          {/if}
          <div class="content">
            {#if hasByline && !same}
              <div class="byline">
                <b>{author(message)}{message.author?.moderator ? ' · ' + t('Moderator') : message.author?.banned ? ' · ' + t('Banned') : message.author?.bot ? ' · Bot' : ''}</b>
                {@render timestamp(message)}
              </div>
            {/if}
            <div class="bubble" class:removed={message.kind === 'deleted'} class:big={big > 0}>
              {#if message.reply_to}
                {@const quote = message.reply_to}
                <button class="quote" onclick={() => jump(quote.id)}><strong>{quote.author_name}</strong><span>{quote.body}</span></button>
              {/if}
              <Content {message} {picture} {open} translation={translated(active.chat, message)}/>
              {#if !hasByline}
                {@render timestamp(message)}
              {:else if same && message.edited}
                <span class="edited">{t('Edited')}</span>
              {/if}
            </div>
            {#if message.reactions?.length || message.earned}
              <div class="reactions">
                {#each message.reactions ?? [] as reaction}
                  <button class:mine={reaction.me || reaction.mine} title={reaction.names?.join(', ')}
                    aria-pressed={!!(reaction.me || reaction.mine)} disabled={!allowed || reacting}
                    onclick={() => react(message.id, reaction.emoji)}>{reaction.emoji} {reaction.count}</button>
                {/each}
                {#if message.earned}<small>☀ +{message.earned} {message.earned === 1 ? 'Ray' : 'Rays'}</small>{/if}
              </div>
            {/if}
          </div>
          {#if message.kind !== 'deleted' && message.kind !== 'paid' && message.kind !== 'request' && viewer && (allowed || room)}
            <div class="tools">
              {#if allowed}<button class="icon" disabled={draft.sending} aria-label={t('Reply') + ' · ' + author(message)} title={t('Reply')} onclick={() => reply(message)}><Reply size={15}/></button>{/if}
              <button class="icon" aria-label={t('More') + ' · ' + author(message)} title={t('More')} onclick={() => open({ kind: 'message', message })}><More size={15}/></button>
            </div>
          {/if}
        </article>
      {/if}
      {/if}
    {:else}
      <div class="empty">{query ? t('No results') : t('Nothing here yet.')}</div>
    {/each}
  </div>
  <footer>
    {#if !pinned}<button class="action down" title={t('Newest first')} aria-label={t('Newest first')} onclick={bottom}><Down size={15}/></button>{/if}
    {#if issue}<p role="alert">{issue} <button class="action" onclick={() => issue = ''}>{t('Close')}</button></p>{/if}
    {#if thinking}<small class="typing">OrienBot is thinking…</small>
    {:else if typing && allowed}<small class="typing">{typing} {typing.includes(', ') ? 'are' : 'is'} typing…</small>{/if}
    {#if allowed && viewer}
      <Composer bind:this={composer} {active} bind:draft {viewer} {client} {picture} {act} {open} {due}
        send={() => { closeSearch(); bottom(); send(); }}/>
    {:else if !viewer || (room && !page.you?.banned)}
      <p>{!viewer ? 'Sign in to Orien Network to write here.' : 'Verify a wallet to write here.'}
        <button class="action" onclick={manageWallets}>{t(viewer ? 'Link a wallet' : 'Sign in')}</button>
        <button class="action" onclick={() => reload()}>{t('Try again')}</button>
      </p>
    {:else if room}<p>{t('Banned from the group chat')}</p>
    {:else}<p>{t('Blocked')} <button class="action" onclick={() => open({ kind: 'details' })}>{t('Unblock')}</button></p>{/if}
  </footer>
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  .heading, .find, .who, .notice, .reactions, article, .day { display: flex; gap: 10px; align-items: center; }
  .heading { padding: 0 22px; min-height: 65px; border-bottom: 1px solid var(--stroke); }
  .who { flex: 1; min-width: 0; text-align: left; }
  .who > span { min-width: 0; }
  .notice { font-size: 12px; padding: 9px 18px; justify-content: center; background: var(--panel); color: var(--quiet); }
  .typing { display: block; margin: 0 0 7px; }
  .who strong, .who small, .quote span { display: block; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .who strong { font-size: 14px; letter-spacing: -.018em; font-weight: 550; }
  small { font-size: 11.5px; color: var(--dim); }
  .find { font-size: 12px; color: var(--dim); min-height: 41px; padding: 0 22px; border-bottom: 1px solid var(--stroke); }
  input, input:focus-visible { flex: 1; color: var(--ink); outline: none; min-width: 0; }
  .transcript { flex: 1; min-height: 0; overflow: auto; overflow-anchor: none; padding: 0 clamp(18px, 2.2vw, 46px) 8px; }
  .more { display: block; margin: 14px auto; }
  .day, .system { justify-content: center; font-size: 11.5px; color: var(--dim); text-align: center; margin: 20px 0 12px; }
  .day::before, .day::after { content: ''; height: 1px; background: var(--divider); flex: 1; }
  article { margin-top: 15px; gap: 9px; align-items: end; }
  article.same { margin-top: 4px; }
  .face { align-self: start; width: 28px; padding-top: 2px; flex: none; }
  .content { max-width: min(76%, 740px); min-width: 0; }
  .byline { display: flex; align-items: baseline; flex-wrap: wrap; gap: 2px 8px; margin: 0 0 5px 3px; font-size: 12px; }
  .byline b { color: var(--quiet); font-weight: 550; }
  .byline + .bubble { width: fit-content; max-width: 100%; }
  .bubble { background: var(--surface); border-radius: 5px 15px 15px; padding: 10px 13px;
    font-size: 13.5px; line-height: 1.5; color: var(--ink); letter-spacing: -.006em; }
  .own { flex-direction: row-reverse; }
  .own .bubble { border-radius: 15px 15px 5px; background: var(--selected); position: relative; isolation: isolate; }
  .own .bubble::before { content: ''; background: var(--accent); opacity: .14; border-radius: inherit; position: absolute; inset: 0; z-index: -1; }
  .bubble.big, .own .bubble.big { background: none; padding: 0 2px; }
  .own .bubble.big::before { display: none; }
  .bubble.big time { display: block; margin: 2px 0 0; }
  .own .bubble.big { text-align: right; }
  .named .bubble { outline: 1px solid var(--accent); }
  .removed { color: var(--dim); font-style: italic; }
  .bubble strong { display: block; margin-top: 3px; font-weight: 570; }
  .quote { white-space: pre-wrap; user-select: text; -webkit-user-select: text; }
  .quote { display: block; text-align: left; max-width: 100%; border-left: 2px solid var(--accent); padding: 1px 0 1px 9px; color: var(--quiet); font-size: 12px; margin: 0 0 6px; }
  time, .edited { display: inline-block; font-size: 10.5px; color: var(--dim); white-space: nowrap; }
  .bubble time, .edited { margin-left: 9px; }
  .own time { color: var(--quiet); }
  .tools { display: flex; opacity: 0; }
  article:hover .tools, .tools:focus-within { opacity: 1; }
  @media (hover: none) { .tools { opacity: 1; } }
  .reactions { margin-top: 4px; gap: 4px; flex-wrap: wrap; }
  .own .reactions { justify-content: end; }
  .reactions button { font-size: 11px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 12px; color: var(--quiet); padding: 2px 7px; }
  .reactions .mine { border-color: var(--accent); }
  footer { padding: 14px 20px 18px; position: relative; }
  footer p { color: var(--dim); font-size: 12.5px; margin: 0 0 9px; text-align: center; }
  .down { position: absolute; right: 23px; bottom: calc(100% + 4px); background: var(--panel); padding: 0; border-radius: 50%; }
  @media (max-width: 800px) {
    .heading { padding: 0 8px; gap: 4px; }
    .tools { flex-direction: column; }
    footer { padding: 10px; }
    .transcript { padding: 0 10px 8px; }
    .content { max-width: calc(100% - 92px); }
  }
</style>
