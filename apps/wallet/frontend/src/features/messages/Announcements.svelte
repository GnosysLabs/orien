<script lang="ts">
  // Orien Announcements: one-way posts from Orien to everyone, under the group
  // chat in Messages. Posts come from the channel itself, full width, with no
  // replies or reactions. Only announcers get the composer and edit or delete.
  import { onMount, tick } from 'svelte';
  import Back from '@lucide/svelte/icons/chevron-left';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Trash from '@lucide/svelte/icons/trash';
  import Check from '@lucide/svelte/icons/check';
  import { display } from '../../preferences.svelte.ts';
  import { announcementMessage, type Act, type Announcement, type Draft, type Message, type Messenger, type ThreadRow } from '../../services/messages.ts';
  import { problem, resetEdit, validDraft, type Panel } from './model.ts';
  import Avatar from './Avatar.svelte';
  import Composer from './Composer.svelte';
  import Content from './Content.svelte';
  import Loading from '../../components/Loading.svelte';

  let { active, act, client, picture, narrow, viewer, back, changed, posted, translated, open, draft = $bindable() }: {
    active: ThreadRow; act: Act; client: Messenger; picture: Messenger['picture']; narrow: boolean;
    viewer: number | null; back: () => void; open: (panel: Panel) => void; draft: Draft;
    /** After reading: the newest id read, so the list drops its dot. */
    changed: (readThrough?: number) => void;
    /** The posts shown, so Messages translates them as it does a chat's messages. */
    posted?: (messages: Message[]) => void;
    /** A post in the reader's language, when "Translate messages" is on. */
    translated?: (id: number) => string | null | undefined;
  } = $props();
  const { t, tr, settings } = display();
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));
  const calendar = $derived(new Intl.DateTimeFormat(settings.language, { weekday: 'short', month: 'short', day: 'numeric', year: 'numeric' }));

  let posts = $state.raw<Announcement[]>([]);
  let more = $state(false);
  let canPost = $state(false);
  let read = 0;
  let loading = $state(true);
  let loadingOlder = $state(false);
  let olderFailed = $state(false);
  let issue = $state('');
  let busy = $state(false);
  let armed = $state<number>();
  let log = $state<HTMLDivElement>();
  let composer = $state<Composer>();
  let disposed = false;
  let first = true;

  // A day heading over the first post of each day, as in the chats.
  const entries = $derived.by(() => {
    let last = '';
    return posts.map(post => {
      const at = new Date(post.created * 1000);
      const date = at.toDateString();
      const newDay = date !== last;
      last = date;
      return { post, message: announcementMessage(post), newDay, date: newDay ? day(at) : '' };
    });
  });

  $effect(() => posted?.(entries.map(entry => entry.message)));
  // Posts the reader switched back to their own words.
  const originals = $state<Record<number, boolean>>({});

  function day(date: Date) {
    const now = new Date();
    if (date.toDateString() === now.toDateString()) return t('Today');
    now.setDate(now.getDate() - 1);
    return date.toDateString() === now.toDateString() ? t('Yesterday') : calendar.format(date);
  }

  export function focus() { composer?.focus(); }
  export function escape() {
    if (armed != null) { armed = undefined; return true; }
    return composer?.escape() ?? false;
  }

  // Follows the newest post until the reader scrolls up, also while pictures,
  // videos and translations load. Only the reader's own hand lets go (a
  // wheel, a swipe, a key, the scrollbar): a scroll event caused by a post
  // growing or shrinking, which WebKit can deliver late and out of order,
  // never does.
  let stuck = true;
  let handled = 0;
  let holding = false;
  const pinned = () => stuck;
  const reader = () => holding || performance.now() - handled < 1200;
  function bottom() {
    stuck = true;
    if (log) log.scrollTop = log.scrollHeight;
  }
  function follow(box: HTMLDivElement) {
    const observer = new ResizeObserver(() => { if (stuck && box.clientHeight) bottom(); });
    observer.observe(box);
    if (box.firstElementChild) observer.observe(box.firstElementChild);
    const touch = () => { handled = performance.now(); };
    // On the log itself, not a post: the scrollbar.
    const press = (event: PointerEvent) => { if (event.target === box) { holding = true; touch(); } };
    const release = () => { if (holding) { holding = false; touch(); } };
    const keys = (event: KeyboardEvent) => {
      if (['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' '].includes(event.key)) touch();
    };
    box.addEventListener('wheel', touch, { passive: true });
    box.addEventListener('touchmove', touch, { passive: true });
    box.addEventListener('keydown', keys);
    box.addEventListener('pointerdown', press);
    window.addEventListener('pointerup', release);
    return { destroy: () => {
      observer.disconnect();
      box.removeEventListener('wheel', touch);
      box.removeEventListener('touchmove', touch);
      box.removeEventListener('keydown', keys);
      box.removeEventListener('pointerdown', press);
      window.removeEventListener('pointerup', release);
    } };
  }

  async function load() {
    try {
      const page = await act({ kind: 'announcements' });
      if (disposed) return;
      const stay = pinned();
      // Keep earlier pages already read in, below the newest page's first post.
      const start = page.messages[0]?.id ?? Infinity;
      const kept = page.more ? posts.filter(post => post.id < start) : [];
      posts = [...kept, ...page.messages];
      if (!kept.length) more = page.more;
      canPost = page.can_post;
      read = Math.max(read, page.read);
      issue = '';
      await tick();
      if (first || stay) bottom();
      void markRead();
    } catch (error) {
      if (!disposed) issue = problem(error);
    } finally {
      loading = false;
    }
  }

  // Opening the channel reads it up to the newest post.
  async function markRead() {
    const newest = posts.at(-1)?.id ?? 0;
    const opened = first;
    first = false;
    if (document.hidden || !newest) return;
    if (newest > read) {
      read = newest;
      try { await act({ kind: 'announceread', upto: newest }); } catch { return; }
    } else if (!opened) return;
    if (!disposed) changed(newest);
  }

  async function older() {
    const before = posts[0]?.id;
    if (!more || loadingOlder || !before || !log) return;
    loadingOlder = true;
    olderFailed = false;
    const fromBottom = log.scrollHeight - log.scrollTop;
    try {
      const page = await act({ kind: 'announcements', before });
      if (disposed) return;
      const earlier = page.messages.filter(post => post.id < before);
      posts = [...earlier, ...posts];
      more = earlier.length > 0 && page.more;
      await tick();
      if (stuck) bottom();
      else if (log) log.scrollTop = log.scrollHeight - fromBottom;
    } catch { olderFailed = true; }
    finally { loadingOlder = false; }
  }

  function scrolled() {
    if (!log || !log.clientHeight) return;
    const near = log.scrollHeight - log.scrollTop - log.clientHeight < 80;
    if (reader()) stuck = near;
    else if (stuck && log.scrollHeight - log.scrollTop - log.clientHeight > 1) bottom();
    if (log.scrollTop < Math.max(300, log.clientHeight) && !olderFailed) void older();
  }

  async function send() {
    if (!canPost || draft.sending || !validDraft(draft, false)) return;
    const editing = !!draft.edit;
    draft.sending = true;
    draft.issue = '';
    try {
      const body = draft.body.trim();
      if (draft.edit) {
        await act({ kind: 'announceedit', id: draft.edit.id, body });
        resetEdit(draft);
      } else {
        const names: string[] = [];
        for (const photo of draft.photos ?? []) {
          photo.uploaded ??= (await act({ kind: 'upload', data: photo.data })).name;
          if (!photo.uploaded) throw 'unconfirmed';
          names.push(photo.uploaded);
        }
        await act({ kind: 'announce', body, pictures: names.length ? names : undefined });
        draft.body = '';
        draft.photos = [];
      }
    } catch (error) {
      if (!disposed) draft.issue = problem(error);
    } finally {
      draft.sending = false;
    }
    await load();
    if (!editing) bottom();
  }

  // Only a second click within four seconds deletes, as in the chats.
  async function remove(post: Announcement) {
    if (armed !== post.id) { armed = post.id; return; }
    armed = undefined;
    busy = true;
    try {
      await act({ kind: 'announceremove', id: post.id });
      if (draft.edit?.id === post.id) resetEdit(draft);
      await load();
    } catch (error) { if (!disposed) issue = problem(error); }
    finally { busy = false; }
  }
  $effect(() => {
    if (armed == null) return;
    const timer = setTimeout(() => armed = undefined, 4000);
    return () => clearTimeout(timer);
  });

  onMount(() => {
    void load();
    const timer = setInterval(() => { if (!document.hidden && !draft.sending && !busy) void load(); }, 15_000);
    const seen = () => { if (!document.hidden) void markRead(); };
    document.addEventListener('visibilitychange', seen);
    return () => {
      disposed = true;
      clearInterval(timer);
      document.removeEventListener('visibilitychange', seen);
    };
  });
</script>

<section aria-label={active.name}>
  <div class="heading">
    {#if narrow}<button class="icon back" aria-label={t('Back')} onclick={back}><Back size={17}/></button>{/if}
    <div class="who">
      <Avatar name={active.name} kind="announcements"/>
      <span><strong>{active.name}</strong><small>{t('Channel')} · Orien Network</small></span>
    </div>
  </div>
  <div class="log" bind:this={log} role="log" aria-label={active.name} aria-busy={loadingOlder} onscroll={scrolled} use:follow>
    <div class="posts">
    {#if olderFailed}<button class="action earlier" onclick={() => { olderFailed = false; void older(); }}>{t('Try again')}</button>{/if}
    {#each entries as { post, message, newDay, date } (post.id)}
      {#if newDay}<h3 class="day">{date}</h3>{/if}
      <article data-id={post.id}>
        <Avatar name={active.name} kind="announcements" size={36}/>
        <div class="post">
          <div class="byline">
            <b>{active.name}</b>
            <time datetime={new Date(post.created * 1000).toISOString()}>{clock.format(post.created * 1000)}</time>
            {#if post.edited}<span class="edited">{t('Edited')}</span>{/if}
            {#if canPost}
              {@const deleting = armed === post.id ? t('Tap again to delete') : t('Delete')}
              <span class="tools">
                <button title={t('Edit')} aria-label={t('Edit')} disabled={!!draft.sending || busy}
                  onclick={() => { armed = undefined; void composer?.edit(message); }}><Pencil size={15}/></button>
                <button class="danger" title={deleting} aria-label={deleting} disabled={!!draft.sending || busy}
                  data-armed={armed === post.id ? '' : undefined} onclick={() => remove(post)}>
                  {#if armed === post.id}<Check size={15}/>{:else}<Trash size={15}/>{/if}
                </button>
              </span>
            {/if}
          </div>
          <div class="content"><Content {message} {picture} {open} youtube={client.youtube}
            translation={translated?.(post.id)} bind:original={originals[post.id]}/></div>
        </div>
      </article>
    {:else}
      <div class="empty">{#if loading}<Loading/>{:else}{t('No announcements yet.')}{/if}</div>
    {/each}
    </div>
  </div>
  <footer class:quiet={!canPost || !viewer}>
    {#if issue}<p role="alert">{tr(issue)} <button class="action" onclick={() => { issue = ''; void load(); }}>{t('Try again')}</button></p>{/if}
    {#if canPost && viewer}
      <Composer bind:this={composer} {active} bind:draft {viewer} {client} {picture} {act} {open} due={false} send={send}/>
    {:else}
      <p>{t('Only Orien can post here.')}</p>
    {/if}
  </footer>
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  .heading, .who, .byline, .tools { display: flex; align-items: center; }
  .heading { gap: 10px; padding: 4px 22px; min-height: 65px; border-bottom: 1px solid var(--stroke); }
  .who { gap: 10px; flex: 1; min-width: 0; }
  .who > span { min-width: 0; }
  .who strong, .who small { display: block; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .who strong { font-size: calc(14px * var(--chat-text, 1)); letter-spacing: -.018em; font-weight: 550; }
  .who small { font-size: calc(11.5px * var(--chat-text, 1)); color: var(--dim); }
  /* Posts run edge to edge between hairlines; their words keep the gutter. */
  .log { flex: 1; min-height: 0; overflow: auto; overflow-anchor: none; --gutter: clamp(18px, 2.2vw, 46px); padding: 0 var(--gutter); }
  .day { margin-inline: calc(var(--gutter) * -1); padding: 18px var(--gutter) 4px; font-size: calc(12px * var(--chat-text, 1)); font-weight: 550; color: var(--dim); }
  article { display: grid; grid-template-columns: 36px minmax(0, 1fr); gap: 12px; margin-inline: calc(var(--gutter) * -1);
    padding: 14px var(--gutter) 18px; border-bottom: 1px solid var(--divider); }
  article:last-child { border-bottom: 0; }
  .posts:has(> .empty) { display: grid; }
  .post { min-width: 0; }
  .byline { gap: 8px; min-height: 22px; font-size: calc(12px * var(--chat-text, 1)); }
  .byline b { color: var(--ink); font-size: calc(13px * var(--chat-text, 1)); font-weight: 560; letter-spacing: -.01em; }
  time, .edited { font-size: calc(11px * var(--chat-text, 1)); color: var(--dim); white-space: nowrap; }
  .edited::before { content: '·'; margin-right: 8px; }
  .content { max-width: 680px; margin-top: 4px; font-size: calc(13.5px * var(--chat-text, 1)); line-height: 1.55; color: var(--ink); letter-spacing: -.006em; }
  .content :global(.media) { max-width: 460px; margin-top: 10px; }
  .tools { gap: 2px; margin-left: auto; opacity: 0; }
  article:is(:hover, :focus-within) .tools { opacity: 1; }
  .tools button { width: 28px; height: 26px; border-radius: 7px; display: grid; place-items: center; color: var(--dim); }
  .tools button:enabled:hover, .tools button[data-armed] { background: var(--selected); color: var(--ink); }
  .tools .danger:is(:enabled:hover, [data-armed]) { color: var(--danger, #ff7b72); }
  @media (hover: none) { .tools { opacity: 1; } }
  .earlier { display: block; margin: 14px auto; }
  .posts { display: flow-root; min-height: 100%; }
  .empty { display: grid; place-items: center; min-height: 100%; color: var(--dim); font-size: calc(12.5px * var(--chat-text, 1)); }
  footer { padding: 14px 20px 18px; }
  footer p { color: var(--dim); font-size: calc(12.5px * var(--chat-text, 1)); margin: 0 0 9px; text-align: center; }
  /* Readers get a quiet line where the composer would be. */
  footer.quiet { padding: 0; border-top: 1px solid var(--stroke); }
  footer.quiet p { margin: 0; padding: 16px 20px; }
  @media (max-width: 800px) {
    .heading { padding: 4px 8px; gap: 4px; }
    footer:not(.quiet) { padding: 10px; }
  }
  /* iPhone: a navigation bar and 16 pt side margins. */
  :global(.phone) .heading { padding: 0 6px 0 2px; gap: 2px; min-height: 56px; }
  :global(.phone) .heading .back { padding: 0; min-width: 40px; color: var(--ink); }
  :global(.phone) .who strong { font-size: calc(1.0625rem * var(--chat-text, 1)); font-weight: 600; letter-spacing: -.02em; line-height: 1.25; }
  :global(.phone) .who small { font-size: calc(.8125rem * var(--chat-text, 1)); line-height: 1.3; }
  :global(.phone) .log { --gutter: 16px; }
  :global(.phone) footer:not(.quiet) { padding: 8px 16px 10px; }
</style>
