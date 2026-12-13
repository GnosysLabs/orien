<script lang="ts">
  import { tick } from 'svelte';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import Reply from '@lucide/svelte/icons/reply';
  import Up from '@lucide/svelte/icons/arrow-up';
  import Down from '@lucide/svelte/icons/arrow-down';
  import { display } from '../../preferences.svelte.ts';
  import { orn } from '../../services/explorer.ts';
  import { messageText, submitOnEnter, type Draft, type Message, type Messenger, type Thread, type ThreadRow } from '../../services/messages.ts';
  import Avatar from './Avatar.svelte';
  import Picture from './Picture.svelte';

  let { active, viewer, page, picture, loadingOlder, older, draft = $bindable(), send }: {
    active: ThreadRow; viewer: number | null; page: Thread; picture: Messenger['picture'];
    loadingOlder: boolean; older: () => void; draft: Draft; send: () => void;
  } = $props();
  const { t, settings } = display();
  const room = $derived(active.chat.kind === 'room');
  const group = $derived(active.chat.kind === 'group');
  const limit = $derived(room ? 500 : 2000);
  const count = $derived(Array.from(draft.body.trim()).length);
  const allowed = $derived(!!viewer && !active.blocked && !page.conversation?.blocked &&
    (!room || (!!page.you?.verified && !page.you.banned)));
  const ready = $derived(allowed && count > 0 && count <= limit && !draft.sending);
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));
  const calendar = $derived(new Intl.DateTimeFormat(settings.language, { weekday: 'short', month: 'short', day: 'numeric', year: 'numeric' }));
  let compose = $state<HTMLTextAreaElement>();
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

  export function focus() { compose?.focus(); }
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
    else if (draft.reply) draft.reply = undefined;
    else return false;
    return true;
  }

  function reply(message: Message) {
    draft.reply = { id: message.id, author: author(message), body: messageText(message, t) };
    compose?.focus();
  }

  function submit() {
    if (!ready) return;
    closeSearch();
    bottom();
    send();
    compose?.focus();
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
  $effect(() => {
    const text = draft.body;
    const field = compose;
    if (field) {
      field.style.height = 'auto';
      if (text) field.style.height = field.scrollHeight + 'px';
    }
  });

  function day(seconds: number) {
    const date = new Date(seconds * 1000);
    const now = new Date();
    if (date.toDateString() === now.toDateString()) return t('Today');
    now.setDate(now.getDate() - 1);
    return date.toDateString() === now.toDateString() ? t('Yesterday') : calendar.format(date);
  }
</script>

<section aria-label={active.name}>
  <div class="heading">
    <Avatar name={active.name} kind={active.chat.kind} file={active.picture} load={picture}/>
    <div class="who">
      <h2>{active.name}</h2>
      <small>{room ? t('Public') + ' · Orien Network' : group
        ? (page.group?.count ?? active.count) + ' ' + t('Members').toLocaleLowerCase(settings.language)
        : active.listing || t('Direct message')}</small>
    </div>
    <button class="icon" aria-label={t('Search messages')} title={t('Search messages')} aria-pressed={finding}
      onclick={() => finding ? closeSearch() : find()}><Search size={16}/></button>
  </div>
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
    {#each visible as message, i (message.id)}
      {@const prior = visible[i - 1]}
      {@const own = mine(message)}
      {@const date = day(message.created)}
      {@const newDay = !prior || date !== day(prior.created)}
      {@const same = !newDay && prior && prior.kind !== 'system' && author(prior) === author(message) && message.created - prior.created < 180}
      {#if newDay}<div class="day">{date}</div>{/if}
      {#if message.kind === 'system'}
        <p class="system">{message.body}</p>
      {:else}
        <article class:own class:same>
          {#if !own && (room || group)}
            <div class="face">{#if !same}<Avatar name={author(message)} file={message.author?.picture} size={28} load={picture}/>{/if}</div>
          {/if}
          <div class="content">
            {#if !same && !own && (room || group)}<b>{author(message)}</b>{/if}
            <div class="bubble" class:removed={message.kind === 'deleted'}>
              {#if message.reply_to}
                <blockquote><strong>{message.reply_to.author_name}</strong><span>{message.reply_to.body}</span></blockquote>
              {/if}
              {#each message.pictures ?? [] as file}
                <div class="photo" style:aspect-ratio={file.width + ' / ' + file.height}><Picture file={file.name} load={picture} label={t('Photos')}/></div>
              {/each}
              <span class="body" dir="auto">{messageText(message, t)}</span>
              {#if (message.kind === 'request' || message.kind === 'paid') && message.amount != null}
                <strong>{orn(message.amount)} ORN</strong>
              {/if}
              <time datetime={new Date(message.created * 1000).toISOString()}>
                {message.edited ? t('Edited') + ' · ' : ''}{clock.format(message.created * 1000)}
              </time>
            </div>
            {#if message.reactions?.length}
              <div class="reactions">{#each message.reactions as reaction}
                <span class:mine={reaction.me}>{reaction.emoji} {reaction.count}</span>
              {/each}</div>
            {/if}
          </div>
          {#if allowed && message.kind !== 'deleted'}
            <button class="icon reply" aria-label={t('Reply') + ' · ' + author(message)} title={t('Reply')} onclick={() => reply(message)}><Reply size={15}/></button>
          {/if}
        </article>
      {/if}
    {:else}
      <div class="empty">{query ? t('No results') : t('Nothing here yet.')}</div>
    {/each}
  </div>
  <footer>
    {#if !pinned}<button class="action down" title={t('Newest first')} aria-label={t('Newest first')} onclick={bottom}><Down size={15}/></button>{/if}
    {#if allowed}
      {#if draft.issue}<p role="status">{draft.issue}</p>{/if}
      {#if draft.reply}
        <div class="quote"><Reply size={14}/><span>{t('Replying to')} {draft.reply.author} · {draft.reply.body}</span>
          <button class="icon" aria-label={t('Stop replying')} onclick={() => draft.reply = undefined}><X size={14}/></button>
        </div>
      {/if}
      <div class="editor">
        <textarea bind:this={compose} bind:value={draft.body} readonly={draft.sending} aria-label={t('Message')}
          placeholder={room ? t('Message everyone') : t('Message') + ' ' + active.name} rows="1"
          onkeydown={event => {
            if (!submitOnEnter(event)) return;
            event.preventDefault();
            if (!event.repeat) submit();
          }}></textarea>
        {#if count > limit - 100}<small class:over={count > limit}>{count}/{limit}</small>{/if}
        <button class="send" aria-label={t('Send')} title={t('Send') + ' (↵)'} aria-busy={!!draft.sending} disabled={!ready} onclick={submit}>
          {#if draft.sending}…{:else}<Up size={17}/>{/if}
        </button>
      </div>
    {:else}
      <p>{!viewer ? 'Sign in to Orien Network in Wallet 1.x, then refresh Messages.'
        : room ? page.you?.banned ? t('Banned from the group chat') : 'Verify a wallet in Orien Network to write in the public chat.' : t('Blocked')}</p>
    {/if}
  </footer>
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  .heading, .find, .quote, .editor, .reactions, article, .day { display: flex; gap: 10px; align-items: center; }
  .heading { padding: 0 22px; min-height: 65px; border-bottom: 1px solid var(--stroke); }
  .who { flex: 1; min-width: 0; }
  h2, .who small, .quote span, blockquote span { display: block; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  h2 { font-size: 14px; letter-spacing: -.018em; font-weight: 550; }
  small { font-size: 11.5px; color: var(--dim); }
  .find, .quote { font-size: 12px; color: var(--dim); min-height: 41px; padding: 0 22px; border-bottom: 1px solid var(--stroke); }
  input, input:focus-visible { flex: 1; color: var(--ink); outline: none; min-width: 0; }
  .transcript { flex: 1; min-height: 0; overflow: auto; overflow-anchor: none; padding: 0 clamp(18px, 2.2vw, 46px) 8px; }
  .more { display: block; margin: 14px auto; }
  .day, .system { justify-content: center; font-size: 11.5px; color: var(--dim); text-align: center; margin: 20px 0 12px; }
  .day::before, .day::after { content: ''; height: 1px; background: var(--divider); flex: 1; }
  article { margin-top: 15px; gap: 9px; align-items: end; }
  article.same { margin-top: 4px; }
  .face { align-self: start; width: 28px; padding-top: 2px; flex: none; }
  .content { max-width: min(76%, 740px); min-width: 0; }
  .content b { display: block; font-size: 12px; margin: 0 0 5px 3px; color: var(--quiet); font-weight: 550; }
  .bubble { background: var(--surface); border-radius: 5px 15px 15px; padding: 10px 13px;
    font-size: 13.5px; line-height: 1.5; color: var(--ink); letter-spacing: -.006em; }
  .own { flex-direction: row-reverse; }
  .own .bubble { border-radius: 15px 15px 5px; background: var(--selected); position: relative; isolation: isolate; }
  .own .bubble::before { content: ''; background: var(--accent); opacity: .14; border-radius: inherit; position: absolute; inset: 0; z-index: -1; }
  .removed { color: var(--dim); font-style: italic; }
  .bubble strong { display: block; margin-top: 3px; font-weight: 570; }
  .body, blockquote { white-space: pre-wrap; user-select: text; -webkit-user-select: text; }
  blockquote { border-left: 2px solid var(--accent); padding: 1px 0 1px 9px; color: var(--quiet); font-size: 12px; margin: 0 0 6px; }
  time { display: inline-block; font-size: 10.5px; color: var(--dim); white-space: nowrap; margin-left: 9px; }
  .own time { color: var(--quiet); }
  .reply { opacity: 0; }
  article:hover .reply, .reply:focus-visible { opacity: 1; }
  .reactions { margin-top: 4px; gap: 4px; flex-wrap: wrap; }
  .own .reactions { justify-content: end; }
  .reactions span { font-size: 11px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 12px; color: var(--quiet); padding: 2px 7px; }
  .reactions .mine { border-color: var(--accent); }
  .photo { width: min(310px, 32vw); max-height: 290px; margin: 4px 0; border-radius: 8px; overflow: hidden; }
  footer { padding: 14px 20px 18px; position: relative; }
  footer p { color: var(--dim); font-size: 12.5px; margin: 0 0 9px; text-align: center; }
  .down { position: absolute; right: 23px; bottom: calc(100% + 4px); background: var(--panel); padding: 0; border-radius: 50%; }
  .quote { border: none; justify-content: start; padding: 0 2px; }
  .quote span { flex: 1; }
  .editor { align-items: end; padding: 8px 9px 8px 14px; background: var(--panel); border: 1px solid var(--stroke); border-radius: 13px; }
  .editor:focus-within { border-color: var(--accent); }
  textarea { flex: 1; background: transparent; outline: none; border: none; font: inherit; font-size: 13.5px; line-height: 20px;
    color: var(--ink); min-width: 0; padding: 5px 0; margin: 0; max-height: 130px; resize: none; }
  textarea::placeholder { color: var(--dim); }
  .send { display: grid; place-items: center; height: 30px; width: 30px; border-radius: 50%; color: var(--background); background: var(--ink); }
  .send:disabled { color: var(--dim); background: var(--selected); opacity: 1; }
  .editor small { line-height: 30px; }
  .over { color: var(--ink); }
</style>
