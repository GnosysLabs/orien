<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import MessageCircle from '@lucide/svelte/icons/message-circle';
  import { setupRobots } from '../../services/robots.ts';
  import { display } from '../../preferences.svelte.ts';
  import { chatKey, mergeThread, rows, type Draft, type Inbox, type Messenger,
    type Thread, type ThreadRow } from '../../services/messages.ts';
  import Chats from './Chats.svelte';
  import Conversation from './Conversation.svelte';

  let { menu, banner, client, exit }: {
    menu: Snippet; banner?: Snippet<[boolean?, boolean?]>; client?: Messenger; exit: () => void;
  } = $props();
  const { t } = display();
  let inbox = $state.raw<Inbox>();
  let selected = $state.raw<ThreadRow>();
  let page = $state.raw<Thread>();
  let issue = $state('');
  let busy = $state(false);
  let loading = $state(false);
  let loadingOlder = $state(false);
  let drafts = $state<Record<string, Draft>>({ room: { body: '' } });
  let seen = $state<Record<string, number>>({});
  let chats = $state<Chats>();
  let conversation = $state<Conversation>();
  let inboxVersion = 0;
  let threadVersion = 0;
  let disposed = false;
  const items = $derived(inbox ? rows(inbox, t('Orien Group Chat')) : []);
  const key = $derived(selected ? chatKey(selected.chat) : 'room');
  const active = $derived(items.find(row => chatKey(row.chat) === key) ?? selected);
  const viewer = $derived(inbox?.me ?? null);

  const clearRobots = setupRobots();
  const pictures = new Map<string, Promise<string>>();
  function picture(name: string) {
    const known = pictures.get(name);
    if (known) return known;
    if (!client?.picture || disposed) return Promise.reject();
    const request = client.picture(name);
    if (pictures.size >= 48) pictures.delete(pictures.keys().next().value!);
    pictures.set(name, request);
    return request;
  }

  function failure(error: unknown) {
    if (disposed) return;
    if (error === 'signed-out' || error === 'account-changed' || error === 'locked') {
      ++inboxVersion;
      ++threadVersion;
      inbox = selected = page = undefined;
      drafts = { room: { body: '' } };
      seen = {};
      pictures.clear();
      clearRobots();
      busy = loading = loadingOlder = false;
      issue = 'Your Orien Network sign-in changed. Reload Messages.';
    } else if (error === 'not-found') {
      page = undefined;
      issue = 'This conversation is no longer available.';
    } else issue = t('Not available');
  }

  function markSeen() {
    const last = page?.messages[page.messages.length - 1];
    if (last) seen[key] = last.id;
  }

  async function loadThread(older = false) {
    if (!client || !selected || selected.chat.kind === 'person') return;
    const id = ++threadVersion;
    loadingOlder = older;
    loading = !older;
    const before = older ? page?.messages[0]?.id : undefined;
    try {
      const next = await client.thread(viewer, selected.chat, before);
      if (id !== threadVersion || disposed) return;
      page = mergeThread(page, next, older);
      markSeen();
      issue = '';
    } catch (e) {
      if (id === threadVersion) failure(e);
    } finally {
      if (id === threadVersion) loading = loadingOlder = false;
    }
  }

  function choose(row: ThreadRow) {
    if (selected && key === chatKey(row.chat) && page) { conversation?.focus(); return; }
    ++threadVersion;
    loading = loadingOlder = false;
    issue = '';
    selected = row;
    drafts[key] ??= { body: '' };
    if (row.chat.kind === 'room') {
      page = inbox?.room;
      markSeen();
    } else if (row.chat.kind === 'person') page = { messages: [] };
    else {
      page = undefined;
      void loadThread();
    }
  }

  export async function refresh() {
    if (!client || disposed || busy) return;
    const id = ++inboxVersion;
    const prior = viewer;
    busy = true;
    try {
      const next = await client.inbox(prior);
      if (disposed || id !== inboxVersion) return;
      if (inbox && prior !== next.me) return failure('account-changed');
      inbox = next;
      issue = '';
      if (!selected || (selected.chat.kind !== 'person' && !items.some(row => chatKey(row.chat) === key))) {
        choose(items[0]!);
      } else if (selected.chat.kind === 'room') {
        page = mergeThread(page, inbox.room);
        markSeen();
      } else if (!loading && !loadingOlder) await loadThread();
    } catch (e) {
      if (id === inboxVersion) failure(e);
    } finally {
      if (id === inboxVersion) busy = false;
    }
  }

  async function send() {
    const draft = drafts[key];
    const target = active;
    const body = draft?.body.trim();
    if (!client || !viewer || !target || !page || !draft || !body || draft.sending) return;
    const { chat } = target;
    const limit = chat.kind === 'room' ? 500 : 2000;
    if (Array.from(body).length > limit || target.blocked || page.conversation?.blocked ||
      (chat.kind === 'room' && (!page.you?.verified || page.you.banned))) return;
    const sentKey = key;
    const author = viewer;
    draft.sending = true;
    draft.issue = '';
    try {
      const receipt = await client.send({ chat, viewer: author, body, replyTo: draft.reply?.id });
      if (disposed || drafts[sentKey] !== draft) return;
      if (!receipt.id || (chat.kind === 'person' && !receipt.conversation)) throw 'unconfirmed';
      const reply = draft.reply;
      draft.body = '';
      draft.reply = undefined;
      // Only an acknowledged send is inserted. Polls and retries never submit a draft.
      if (key === sentKey && page) {
        if (chat.kind === 'person' && receipt.conversation) {
          selected = { ...target, chat: { kind: 'direct', id: receipt.conversation } };
          drafts[key] = { body: '' };
        }
        ++threadVersion;
        loadingOlder = loading = false;
        if (!page.messages.some(m => m.id === receipt.id)) {
          page = { ...page, messages: [...page.messages, {
            id: receipt.id, body, mine: true, sender: author, created: Math.floor(Date.now() / 1000),
            reply_to: reply && { id: reply.id, author_name: reply.author, body: reply.body },
          }] };
        }
        markSeen();
      }
      ++inboxVersion;
      busy = false;
      void refresh();
    } catch (e) {
      if (disposed || drafts[sentKey] !== draft) return;
      if (e === 'signed-out' || e === 'account-changed' || e === 'locked') failure(e);
      else if (e === 'unconfirmed') draft.issue = 'Delivery is uncertain. Refresh this chat before sending again.';
      else if (e === 'recovery') draft.issue = 'This looks like a recovery phrase. Keep those words private.';
      else if (e === 'slow-down') draft.issue = 'Wait a moment before sending again.';
      else if (e === 'not-found') draft.issue = 'Recipient unavailable. Choose the recipient again.';
      else draft.issue = 'Message not sent. Your draft is still here.';
    } finally {
      draft.sending = false;
    }
  }

  export function keyboard(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      chats?.search();
    } else if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'f') {
      event.preventDefault();
      conversation?.find();
    } else if (event.key === 'Escape') {
      if (!conversation?.escape() && !chats?.escape()) exit();
    }
  }

  onMount(() => {
    void refresh();
    let polls = 0;
    const timer = setInterval(() => {
      if (!document.hasFocus() || document.hidden || !inbox || busy || loading || loadingOlder || drafts[key]?.sending) return;
      if (++polls % 3 === 0 || selected?.chat.kind === 'person') void refresh();
      else void loadThread();
    }, 10_000);
    return () => {
      disposed = true;
      ++threadVersion; ++inboxVersion;
      pictures.clear();
      clearRobots();
      clearInterval(timer);
    };
  });
</script>

<div class="messages">
  <header data-tauri-drag-region>
    {@render menu()}
    <h1><MessageCircle size={17}/>{t('Messages')}</h1>
    <div class="drag" data-tauri-drag-region></div>
    {#if inbox?.name}<span>@{inbox.name}</span>{/if}
    {@render banner?.(busy || loading, true)}
  </header>
  {#if issue}
    <div class="warning" role="status">{issue} <button class="action" disabled={busy} onclick={refresh}>{t('Try again')}</button></div>
  {/if}
  {#if inbox && client}
    <main>
      <Chats bind:this={chats} {items} {viewer} {client} {picture} {choose} {drafts} {seen} {failure} current={key}/>
      {#if active && page}
        {#key key}
          <Conversation bind:this={conversation} {active} {viewer} {page} {picture} {loadingOlder}
            older={() => loadThread(true)} bind:draft={drafts[key]!} {send}/>
        {/key}
      {:else}<div class="empty">{t(loading ? 'Loading…' : 'Not available')}</div>{/if}
    </main>
  {:else if !issue}
    <div class="empty" role="status">{t(client ? 'Loading…' : 'Not available')}</div>
  {/if}
</div>

<style>
  .messages { height: 100%; display: flex; flex-direction: column; }
  header, h1, .warning { display: flex; align-items: center; gap: 10px; }
  header { min-height: 50px; padding: 0 20px 0 var(--traffic, 26px); border-bottom: 1px solid var(--stroke); }
  .drag { flex: 1; align-self: stretch; }
  h1 { font-size: 13px; font-weight: 540; }
  header span, .warning { color: var(--dim); font-size: 12px; }
  .warning { padding: 10px; justify-content: center; border-bottom: 1px solid var(--stroke); }
  .messages > :is(.warning, main, .empty) { margin-left: var(--inset, 0px); }
  main { display: grid; grid-template-columns: clamp(260px, 24vw, 350px) minmax(0, 1fr); flex: 1; min-height: 0; }
  @media (max-width: 780px) { main { grid-template-columns: 205px minmax(0, 1fr); } }
</style>
