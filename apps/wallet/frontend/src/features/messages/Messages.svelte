<script lang="ts">
  import { useWalletSettings } from '../settings/navigation.ts';
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import MessageCircle from '@lucide/svelte/icons/message-circle';
  import TextSize from '@lucide/svelte/icons/a-large-small';
  import Languages from '@lucide/svelte/icons/languages';
  import { setupRobots } from '../../services/robots.ts';
  import { display } from '../../preferences.svelte.ts';
  import { chatKey, matchesMessage, mergeThread, messageText, rows, threadUnread, type Act, type Chat, type Inbox,
    type Message, type Messenger, type Person, type Receipt, type SharedPost, type Shout, type Thread, type ThreadRow } from '../../services/messages.ts';
  import { notOpen } from './shout.ts';
  import { canTranslate, deliver, deliverSticker, outgoingMessage, outgoingParts, outgoingSticker, personRow, problem, resetEdit, rewordable,
    translationKey, translationSources, validDraft, type Effects, type Panel, type TranslationSource } from './model.ts';
  import type { StickerMood } from '../pets/stickers.ts';
  import type { Mailbox, MessageTarget } from './mailbox.svelte.ts';
  import Chats from './Chats.svelte';
  import Conversation from './Conversation.svelte';
  import Options from './Options.svelte';
  import Pet from '../pets/Pet.svelte';
  import Announcements from './Announcements.svelte';
  import { phone } from '../../platform.ts';
  import HoverCard from '../community/HoverCard.svelte';
  import Dialog from '../community/Dialog.svelte';
  import Loading from '../../components/Loading.svelte';
  import ChatText from '../../components/ChatText.svelte';
  import { popup } from '../../components/popup.ts';
  import { refit } from '../looks/fit.ts';
  import Toast from '../../components/Toast.svelte';
  import { FeedState, setFeed, type FeedMemory } from '../community/feed.svelte.ts';
  import { typed } from '../memes/reader.ts';
  import { drawable } from '../memes/templates.ts';
  import { linkedPost } from '../community/postLink.ts';
  import type { Tip } from '../community/tips.ts';
  import type { CommunityClient } from '../../services/community.ts';
  import { superSource } from '../looks/supers.svelte.ts';

  let { menu, banner, client, exit, mailbox, owner, openPost, names = {}, community, feedMemory, viewProfile, openShop, tip }: {
    community?: CommunityClient; feedMemory?: FeedMemory; viewProfile?: (name: string) => void;
    /** The wallet a profile card's Tip pays from: the same ORN send as Community's tips. */
    tip?: Tip;
    /** The Rays shop, on a tab: the effect picker opens it on Send effects, the sticker picker on Stickers. */
    openShop?: (tab: string) => void;
    names?: Record<string, string>;
    openPost?: (id: number) => void;
    menu: Snippet; banner?: Snippet<[boolean?, boolean?]>; client?: Messenger; exit: () => void;
    mailbox: Mailbox; owner: string;
  } = $props();
  const manageWallets = useWalletSettings();
  const { t, tr, format, settings } = display();
  // The small profile card on hover (and its tip, list and card dialogs) uses
  // the same Community loader; "View profile" goes to the Community page.
  const cards = untrack(() => community && feedMemory
    ? setFeed(new FeedState(community, feedMemory, { message: target => void navigate(target), explorer: () => {}, tip }, settings.language)) : undefined);
  if (cards && viewProfile) cards.profile = name => viewProfile(name);
  // Share the chats' pictures, so a face already in the list is instant on the card.
  if (cards) { cards.picture = name => picture(name); cards.say = format; }
  // Clicking a face or name opens the same small profile card as hovering does.
  // OrienBot and Oriens (pets) have no Community profile: they open this chat's
  // own panel, drawn as on their messages, with Mention. An @mention may not
  // say which it is; their messages here do.
  function showPerson(person: Pick<Person, 'name' | 'bot' | 'pet'> & { id?: number }) {
    const seen = person.id == null ? undefined : page?.messages.find(m => m.author?.id === person.id)?.author;
    if (!cards || person.bot || person.pet || seen?.bot || seen?.pet) return false;
    // What the chat already shows of them opens the card at once (no loading line).
    const face = seen ?? page?.messages.find(m => m.author?.name?.toLowerCase() === person.name.toLowerCase())?.author;
    const known = { ...face, ...person } as Partial<Person>;
    cards.dialog = { kind: 'card', name: person.name, person: { id: known.id, name: person.name, picture: known.picture, look: known.look } };
    return true;
  }
  // Mention writes @Name in the group chat, for a linked wallet, and in a private group,
  // whose members can all write there.
  $effect(() => {
    if (!cards) return;
    const d = drafts[key];
    const kind = active?.chat.kind;
    cards.mention = (kind === 'group' || (kind === 'room' && page?.you?.verified && !page.you.banned)) && d && !d.edit && !d.sending
      ? name => { d.body += (d.body && !/\s$/.test(d.body) ? ' ' : '') + '@' + name + ' '; void tick().then(() => conversation?.focus()); }
      : undefined;
  });
  let inbox = $state.raw<Inbox>();
  let selected = $state.raw<ThreadRow>();
  let page = $state.raw<Thread>();
  let issue = $state('');
  let busy = $state(false);
  /** When the open chat's last read that worked was asked for. */
  let read = $state(0);
  let loading = $state(false);
  let loadingOlder = $state(false);
  let olderFailed = $state(false);
  let seen = $state<Record<string, number>>({});
  let chats = $state<Chats>();
  let conversation = $state<Conversation>();
  let channel = $state<Announcements>();
  let panel = $state.raw<Panel>();
  let width = $state(window.innerWidth);
  let translating = $state(false);
  let sizing = $state(false);
  let sizer = $state<HTMLButtonElement>();
  // Names shrink to fit, so they measure again at the new size.
  $effect(() => { void settings.chatText; refit(); });
  let botWait = $state<number>();
  let botExpiry: ReturnType<typeof setTimeout>;
  let warm = false;
  let translations = $state<Record<string, string | null>>({});
  const narrow = $derived(width <= 700);
  const drafts = $derived(mailbox.drafts);
  const items = $derived(inbox ? rows(inbox, t('Orien Group Chat'), t('Adopt an Orien'), t('Orien Announcements')) : []);
  const key = $derived(selected ? chatKey(selected.chat) : '');
  const active = $derived(items.find(row => chatKey(row.chat) === key) ?? selected);
  const viewer = $derived(inbox?.me ?? null);
  const unread = (row: ThreadRow) => threadUnread(row, key, seen, mailbox);
  // Your send effects, as the Rays shop has them: read the first time the
  // picker opens, kept for a minute, and read again after going to the shop.
  let effectsRead: { viewer: number; at: number; list: ReturnType<Effects['owned']> } | undefined;
  const effects = $derived.by((): Effects | undefined => {
    const shop = community, me = viewer;
    if (!shop || !me) return;
    return {
      owned() {
        if (effectsRead?.viewer !== me || Date.now() - effectsRead.at > 60_000) {
          const list = shop.request(me, { kind: 'shop' }).then(found => found.items.filter(item => item.slot === 'send')
            .map(item => ({ id: item.id, price: Number(item.price), owned: item.owned || found.free })));
          effectsRead = { viewer: me, at: Date.now(), list };
          list.catch(() => { if (effectsRead?.list === list) effectsRead = undefined; });
        }
        return effectsRead!.list;
      },
      shop: openShop && (() => { effectsRead = undefined; openShop('Send effects'); }),
    };
  });
  $effect(() => { if (inbox) mailbox.unread = !!viewer && items.some(unread); });
  // The Super switch reads your Rays (or Free) from here when it first opens.
  $effect(() => {
    const id = viewer;
    const reader = community;
    if (inbox) superSource(id, reader && id ? () => reader.request(id, { kind: 'rays' }) : undefined);
  });

  let inboxVersion = 0;
  let threadVersion = 0;
  let session = 0;
  let navigation = 0;
  let disposed = false;
  let syncingRead = false;
  let serverRead = 0;
  const clearRobots = setupRobots();
  const pictures = new Map<string, Promise<string>>();
  const cache = new Map<string, Thread>();
  const attempted = new Map<string, number>();
  const previews: (() => Promise<void>)[] = [];
  let translatingPreviews = false;
  function picture(name: string) {
    // Your own photo on its way, straight from the box.
    if (name.startsWith('data:image/')) return Promise.resolve(name);
    const known = mailbox.gifs.cachedImage(name) ?? pictures.get(name);
    if (known) return known;
    if (!client?.picture || disposed) return Promise.reject();
    const request = client.picture(name);
    if (pictures.size >= 48) pictures.delete(pictures.keys().next().value!);
    pictures.set(name, request);
    void request.catch(() => { if (pictures.get(name) === request) pictures.delete(name); });
    return request;
  }

  function expired(error: unknown) {
    if (!['signed-out', 'account-changed', 'locked'].includes(String(error))) return false;
    if (disposed) return true;
    ++session; ++navigation;
    clearTimeout(botExpiry);
    botWait = undefined;
    ++inboxVersion;
    ++threadVersion;
    inbox = selected = page = panel = undefined;
    mailbox.account(undefined);
    mailbox.target = undefined;
    seen = {};
    translating = syncingRead = false;
    serverRead = 0;
    translations = {};
    attempted.clear(); previews.length = 0;
    pictures.clear();
    cache.clear();
    clearRobots();
    busy = loading = loadingOlder = olderFailed = false;
    issue = problem(error);
    return true;
  }
  const act: Act = async action => {
    if (disposed || !client || !inbox) throw 'locked';
    const version = session;
    try {
      const result = await client.action(viewer, action);
      if (disposed || version !== session) throw 'locked';
      return result;
    } catch (error) {
      if (version === session) expired(error);
      throw error;
    }
  };

  function readRoom(id: number) {
    mailbox.save(id);
    if (syncingRead || !viewer || id <= serverRead) return;
    syncingRead = true;
    const version = session;
    void act({ kind: 'read', id }).then(() => serverRead = Math.max(id, serverRead))
      .catch(() => {}).finally(() => { if (version === session) syncingRead = false; });
  }
  function petChanged(readThrough?: number) {
    if (disposed || key !== 'pet') return;
    if (readThrough) seen.pet = Math.max(seen.pet ?? 0, readThrough);
    void refresh(false);
  }
  // The channel loads its own posts. Its page here lists them, so they are
  // translated, searched and shown like the open chat's messages.
  function posted(messages: Message[]) {
    if (!disposed && key === 'announcements') page = { messages };
  }
  function announced(readThrough?: number) {
    if (disposed || key !== 'announcements') return;
    if (readThrough) seen.announcements = Math.max(seen.announcements ?? 0, readThrough);
    void refresh(false);
  }

  function markSeen() {
    if (!page || !selected || document.hidden || !document.hasFocus()) return;
    const last = page.messages.at(-1);
    if (!last) return;
    seen[key] = last.id;
    if (key === 'room') readRoom(last.id);
    if (selected.chat.kind === 'direct' && selected.chat.id === mailbox.latest?.conversation) {
      mailbox.latest = mailbox.notice = undefined;
    }
  }

  const sources = $derived(translationSources(page?.messages ?? []));

  function translated(chat: Chat, source: TranslationSource) {
    return translating && canTranslate(source) ? translations[translationKey(chat, source, settings.language)] : undefined;
  }

  function threadTranslation(id: number) {
    if (!translating) return;
    const source = sources.get(id);
    return active && source ? translated(active.chat, source) : undefined;
  }

  // Only search history already available to this account. Looking in the
  // inbox must not open a private group or mark any messages read.
  const roomHistory = $derived.by(() => {
    if (key === 'room' && page) return page.messages;
    const cached = cache.get('room');
    if (!inbox) return [];
    if (cached && (cached.version ?? 0) > (inbox.room.version ?? 0)) return cached.messages;
    return mergeThread(cached, inbox.room).messages;
  });
  const roomSources = $derived(translating ? (key === 'room' ? sources : translationSources(roomHistory)) : undefined);

  function groupMatch(row: ThreadRow, query: string) {
    const name = chatKey(row.chat);
    const messages = name === 'room' ? roomHistory : (name === key ? page : cache.get(name))?.messages ?? [];
    const translation = (id: number) => {
      const source = roomSources?.get(id);
      return source && translated(row.chat, source);
    };
    const matches = (m: Message) =>
      matchesMessage(m, query, name === 'room' ? translation : undefined, m.mine ? t('You') : undefined, messageText(m, t), spoken);
    if (row.last && row.last.id > (messages.at(-1)?.id ?? 0) && matches(row.last)) return row.last;
    for (let i = messages.length - 1; i >= 0; i--) {
      if (matches(messages[i]!)) return messages[i];
    }
  }

  // Read one recent direct thread at a time. Peeking never clears its unread mark.
  async function preload() {
    if (warm || !viewer || !client || !inbox) return;
    const id = session;
    warm = true;
    try {
      for (const item of inbox.conversations.slice(0, 12)) {
        // Leave room for the active chat and for navigation away from Messages.
        await new Promise(resolve => setTimeout(resolve, 650));
        if (disposed || document.hidden || id !== session) break;
        const chat = { kind: 'direct', id: item.id } as const;
        const name = chatKey(chat);
        if (cache.has(name) || name === key) continue;
        const preview = await client.thread(viewer, chat);
        if (!disposed && id === session && name !== key && !cache.has(name)
          && inbox?.conversations.some(c => c.id === item.id)) cache.set(name, preview);
      }
    } catch (error) { if (id === session) expired(error); }
    finally { warm = false; }
  }

  // A preview costs a translation and an account check. Use one worker
  // across inbox updates. Opening a chat takes its message out of the queue.
  async function translatePreviews() {
    if (translatingPreviews) return;
    translatingPreviews = true;
    try {
      while (!disposed && previews.length) {
        await mailbox.waitForPreview();
        if (disposed || document.hidden || !translating) break;
        await previews.shift()?.();
      }
    } finally { translatingPreviews = false; }
  }

  // Translate message IDs, never drafts. A failed translation leaves the original visible.
  $effect(() => {
    if (!translating || !inbox) return;
    const lang = settings.language;
    const tasks: [Chat, Iterable<TranslationSource>][] = [];
    if (active && page) tasks.push([active.chat, sources.values()]);
    for (const item of items.slice(0, 21)) {
      if (item.last && chatKey(item.chat) !== key) tasks.push([item.chat, [item.last]]);
    }
    untrack(() => {
      previews.length = 0;
      const version = session;
      const current = () => !disposed && session === version && translating && settings.language === lang;
      for (const [chat, messages] of tasks) {
        if (chat.kind !== 'room' && chat.kind !== 'direct' && chat.kind !== 'group' && chat.kind !== 'announcements') continue;
        const pending: TranslationSource[] = [];
        for (const m of messages) {
          if (!canTranslate(m)) continue;
          const k = translationKey(chat, m, lang);
          if (k in translations || Date.now() - (attempted.get(k) ?? 0) <= 60_000) continue;
          pending.push(m);
          if (pending.length === 25) break;
        }
        if (!pending.length) continue;
        async function translate() {
          if (!current()) return;
          for (const m of pending) attempted.set(translationKey(chat, m, lang), Date.now());
          try {
            const result = await act({ kind: 'translate', chat, ids: pending.map(m => m.id), lang });
            if (!current()) return;
            for (const m of pending) translations[translationKey(chat, m, lang)] = result.translations[m.id] ?? null;
          } catch { /* Either participant can turn off translation. */ }
        }
        if (chatKey(chat) === key) void translate();
        else previews.push(translate);
      }
      void translatePreviews();
    });
  });

  // Posts sent as a link, as in a direct message, are read from the Market. The message only
  // says which one. Each is read again now and then while its chat is open.
  let linked = $state.raw<Record<number, SharedPost>>({});
  const looked = new Map<number, number>();
  const linkedIds = (messages: Message[] = []) => messages.flatMap(m => (!m.kind || m.kind === 'text') && !m.post ? linkedPost(m.body)?.post ?? [] : []);
  $effect(() => {
    if (!cards || !page) return;
    const wanted = linkedIds(page.messages);
    untrack(() => {
      const version = session;
      const ids = [...new Set(wanted)].filter(id => Date.now() - (looked.get(id) ?? 0) > (linked[id] ? 300_000 : 60_000)).slice(-20);
      for (const id of ids) {
        looked.set(id, Date.now());
        void cards.ready().then(() => cards.call({ kind: 'thread', id })).then(({ post }) => post ?? { id, gone: true },
          error => { if (error === 'not-found') return { id, gone: true }; throw error; }).then(post => {
          if (!disposed && session === version) linked = { ...linked, [id]: post };
        }).catch(() => { /* Looked up again with a later read of the chat. */ });
      }
    });
  });

  // A post shared from the Community is translated as in the feed. A meme's
  // captions are its post's words; ready ones come with the app.
  const postKey = (post: number) => ['post', post, settings.language].join('/');
  const spoken = (post: number) => translating ? translations[postKey(post)] : undefined;
  $effect(() => {
    if (!translating || !cards || !page) return;
    const lang = settings.language;
    const shared = [...page.messages.map(m => m.post), ...linkedIds(page.messages).map(id => linked[id])]
      .flatMap(post => post && !post.gone && (post.kind ?? 'post') === 'post' && post.body && !(drawable(post.meme) && !typed(post.meme, lang)) ? post.id : []);
    untrack(() => {
      const version = session;
      const ids = [...new Set(shared)].filter(id => !(postKey(id) in translations) && Date.now() - (attempted.get(postKey(id)) ?? 0) > 60_000).slice(-40);
      if (!ids.length) return;
      for (const id of ids) attempted.set(postKey(id), Date.now());
      void cards.ready().then(() => cards.call({ kind: 'translate', lang, ids })).then(result => {
        if (disposed || session !== version || !translating) return;
        for (const id of ids) translations[['post', id, lang].join('/')] = result.translations[id] ?? null;
      }).catch(() => { /* It stays as written. */ });
    });
  });

  async function toggleTranslation() {
    const on = !translating;
    try {
      if (viewer) await act({ kind: 'preference', on });
      translating = on;
      if (!on) { translations = {}; attempted.clear(); previews.length = 0; }
    } catch (error) { if (!expired(error)) issue = problem(error); }
  }

  async function loadThread(older = false, changedId?: number) {
    if (!client || !selected || ['person', 'pet', 'announcements'].includes(selected.chat.kind)) return;
    const before = older ? page?.messages[0]?.id : undefined;
    if (older && (loading || loadingOlder || !before || !page?.more || selected.chat.kind === 'direct')) return;
    if (older) olderFailed = false;
    const id = ++threadVersion, asked = Date.now();
    loadingOlder = older;
    loading = !older;
    const cursor = !older && key === 'room' && page?.version != null
      ? { after: page.messages.at(-1)?.id ?? 0, changes: page.version } : undefined;
    const open = !older && !document.hidden && document.hasFocus();
    try {
      const chat = selected.chat;
      let next = await client.thread(viewer, chat, before, cursor, open);
      if (id !== threadVersion || disposed) return;
      // Away long enough that more than a page came in: jump to the newest
      // messages instead of crawling forward from the old spot.
      if (cursor && next.more) {
        next = await client.thread(viewer, chat, undefined, undefined, open);
        if (id !== threadVersion || disposed) return;
        page = undefined;
      }
      // Group pages have no change cursor. Refresh an older message after a
      // local edit, reaction or removal without losing the reader's position.
      if (chat.kind === 'group' && changedId && page && next.messages[0] && changedId < next.messages[0].id) {
        const olderPage = await client.thread(viewer, chat, changedId + 1);
        if (id !== threadVersion || disposed) return;
        const updates = new Map(olderPage.messages.map(m => [m.id, m]));
        page = { ...page, messages: page.messages.map(m => updates.get(m.id) ?? m) };
      }
      page = mergeThread(page, next, older);
      if (key === 'room' && botWait && page.messages.some(m => m.author?.bot && m.reply_to?.id === botWait)) botWait = undefined;
      cache.set(key, page);
      if (!older) read = asked;
      if (open) markSeen();
      issue = '';
    } catch (error) {
      if (id !== threadVersion || disposed || expired(error)) return;
      if (older && error !== 'not-found') { olderFailed = true; return; }
      if (error === 'not-found') { cache.delete(key); page = undefined; }
      issue = problem(error);
    } finally {
      if (id === threadVersion) loading = loadingOlder = false;
    }
  }

  async function choose(row?: ThreadRow, search?: string) {
    const id = ++navigation;
    panel = undefined;
    if (row && selected && key === chatKey(row.chat) && page) {
      if (search) void conversation?.find(search);
      else (conversation ?? channel)?.focus();
      return;
    }
    ++threadVersion;
    if (drafts[key] && !drafts[key]!.sending) resetEdit(drafts[key]!);
    loading = loadingOlder = olderFailed = false;
    issue = '';
    selected = row;
    page = undefined;
    read = 0;
    if (!row) return;
    drafts[key] ??= { body: '' };
    if (['person', 'pet', 'announcements'].includes(row.chat.kind)) page = { messages: [] };
    else {
      page = cache.get(key) ?? (key === 'room' ? inbox?.room : undefined);
      if (key === 'room') markSeen();
      const pending = loadThread();
      if (!page) await pending;
    }
    await tick();
    if (id !== navigation) return;
    if (search) void conversation?.find(search);
    else if (!narrow) (conversation ?? channel)?.focus();
  }

  export async function navigate(target: MessageTarget) {
    if (!inbox) { mailbox.target = target; return; }
    const id = ++navigation;
    try {
      if (!viewer && !('room' in target)) {
        mailbox.target = target;
        choose(items[0]);
        issue = 'Sign in to Orien Network to open private chats.';
        return;
      }
      if ('address' in target || 'person' in target) {
        const person = 'person' in target ? target.person : await act({ kind: 'contact', address: target.address });
        if (id !== navigation || disposed) return;
        if (!person.id || !person.name || person.id === viewer) { issue = 'Choose another Orien Network member.'; return; }
        choose(personRow(items, person));
        return;
      }
      const row = 'conversation' in target ? items.find(item => item.chat.kind === 'direct' && item.chat.id === target.conversation)
        : 'group' in target ? items.find(item => item.chat.kind === 'group' && item.chat.id === target.group)
        : 'pet' in target ? items.find(item => item.chat.kind === 'pet')
        : target.room ? items[0] : items.find(unread) ?? items[0];
      if (!row) { issue = problem('not-found'); return; }
      choose(row);
      if ('room' in target && target.room) {
        await tick();
        void conversation?.jump(target.room);
      }
    } catch (error) {
      if (!disposed && id === navigation) issue = error === 'not-found' ? 'No Orien Network profile found for this address.' : problem(error);
    }
  }

  export function home() {
    if (narrow) choose();
    else chats?.search();
  }

  export async function refresh(force = true) {
    if (!client || disposed || busy) return;
    const id = ++inboxVersion;
    const prior = viewer;
    const first = !inbox;
    busy = true;
    try {
      const next = await client.inbox(prior);
      if (disposed || id !== inboxVersion) return;
      if (inbox && prior !== next.me && prior != null) { expired('account-changed'); return; }
      if (!Array.isArray(next.conversations) || !Array.isArray(next.groups) || !Array.isArray(next.room.messages)) throw 'unavailable';
      if (!first && prior !== next.me) {
        ++session;
        seen = {};
        choose();
        translations = {};
        attempted.clear(); previews.length = 0;
        cache.clear();
      }
      mailbox.account(next.me);
      inbox = next;
      const present = new Set(items.map(row => chatKey(row.chat)));
      for (const name of new Set([...cache.keys(), ...Object.keys(drafts)])) {
        if (!name.startsWith('person:') && !present.has(name)) {
          cache.delete(name);
          delete drafts[name];
          delete seen[name];
        }
      }
      serverRead = Math.max(serverRead, next.roomRead ?? 0);
      mailbox.save(serverRead);
      const last = next.room.messages.at(-1);
      if (last?.mine) readRoom(last.id);
      const recent = next.conversations.filter(c => c.unread && c.last).sort((a, b) => b.last!.id - a.last!.id)[0];
      mailbox.notify(recent ? { conversation: recent.id, message: recent.last!.id } : undefined,
        active?.chat.kind === 'direct' ? active.chat.id : undefined);
      if (first || prior !== viewer) {
        if (viewer) void act({ kind: 'translation' }).then(result => translating = result.on).catch(() => {});
        else translating = true;
      }
      issue = '';
      if (first) void preload();
      if (mailbox.target && (first || viewer)) {
        const target = mailbox.target;
        mailbox.target = undefined;
        await navigate(target);
      } else if (selected && selected.chat.kind !== 'person' && !items.some(row => chatKey(row.chat) === key)) {
        forget();
        issue = 'This conversation is no longer available.';
      } else if (!selected && !first && prior !== viewer) choose(items[0]);
      else if (force && selected && !loadingOlder) await loadThread();
    } catch (e) {
      if (id === inboxVersion && !expired(e)) issue = problem(e);
    } finally {
      if (id === inboxVersion) busy = false;
    }
  }

  function forget() {
    cache.delete(key);
    delete drafts[key];
    choose();
  }

  async function changed(remove = false, created?: ThreadRow, changedId?: number) {
    ++inboxVersion;
    busy = false;
    if (remove) forget();
    if (created) choose(created);
    if (changedId != null) await Promise.all([refresh(false), loadThread(false, changedId)]);
    else await refresh(!created);
  }

  // A shout started or ended here shows at once, before the next read of
  // the group chat. A read already on its way is older: it's dropped.
  function shouted(shout: Shout | null) {
    if (disposed || key !== 'room' || !page) return;
    ++threadVersion;
    loading = loadingOlder = false;
    page = { ...page, shout };
    cache.set(key, page);
  }

  // After Orien Network takes a message: your own effect plays from it,
  // OrienBot's answer is awaited, a first message moves the chat to its conversation.
  function afterSend(from: string, chat: Chat, receipt: Receipt, effect?: string) {
    const id = receipt.id, bot = receipt.bot;
    if (drafts[from]) drafts[from].consolidate = receipt.consolidate === true;
    // Your own effect plays at once, not when the chat next reads its messages.
    if (effect) void tick().then(() => { if (!disposed && key === chatKey(chat)) conversation?.sent(effect, id); });
    if (bot === 'thinking') {
      botWait = id;
      clearTimeout(botExpiry);
      botExpiry = setTimeout(() => botWait = undefined, 60_000);
    }
    if (bot === 'busy' && drafts[from]) drafts[from].issue = 'OrienBot is busy. Try again in a few minutes.';
    const to = chatKey(chat);
    if (to === from) return;
    if (key === from && selected) selected = { ...(active ?? selected), chat };
    if (drafts[from]) { drafts[to] = drafts[from]; delete drafts[from]; }
    const moving = mailbox.outbox[from] ?? [];
    for (const out of moving) out.chat = chat;
    delete mailbox.outbox[from];
    mailbox.outbox[to] = [...(mailbox.outbox[to] ?? []), ...moving];
  }

  // Messages on their way go one at a time in each chat, in the order written.
  // One that doesn't go stays with Try again; the ones after it still go.
  const flushing = new Set<string>();
  async function flush(from: string) {
    if (flushing.has(from) || !client || !viewer) return;
    flushing.add(from);
    const version = session, me = viewer, messenger = client;
    let at = from;
    try {
      for (;;) {
        const out = mailbox.outbox[at]?.find(item => item.id == null && !item.failed);
        if (!out || disposed || session !== version) return;
        try {
          for (const photo of out.photos ?? []) {
            photo.uploaded ??= (await messenger.action(me, { kind: 'upload', data: photo.data })).name;
            if (!photo.uploaded) throw 'unconfirmed';
            // The chat's copy then shows your photo at once, not after loading it back.
            if (!pictures.has(photo.uploaded)) pictures.set(photo.uploaded, Promise.resolve(photo.data));
          }
          const receipt = await messenger.send({ chat: out.chat, viewer: me, body: out.body, replyTo: out.reply?.id, gif: out.gif,
            pictures: out.photos?.map(photo => photo.uploaded!), clientId: out.clientId,
            ...(out.effect ? { effect: out.effect } : {}), ...(out.sticker ? { sticker: out.sticker } : {}) });
          if (disposed || session !== version) return;
          if (!receipt.id || (out.chat.kind === 'person' && !receipt.conversation)) throw 'unconfirmed';
          out.id = receipt.id;
          const chat = out.chat.kind === 'person' ? { kind: 'direct' as const, id: receipt.conversation! } : out.chat;
          afterSend(at, chat, receipt, out.effect);
          // The chat shows it with its next read; until then it stays where it is.
          if (key === chatKey(chat)) void loadThread(false);
          void refresh(false);
          // A first message made the conversation: the rest go there.
          if (chatKey(chat) !== at) {
            flushing.delete(at);
            at = chatKey(chat);
            if (flushing.has(at)) { at = ''; return; }
            flushing.add(at);
          }
        } catch (error) {
          if (disposed || session !== version || expired(error)) return;
          const draft = drafts[at];
          // What it says has to change: back in the box, when the box is free.
          if (rewordable(error) && key === at && draft && !draft.body.trim() && !draft.photos?.length && !draft.gif && !draft.edit && !out.sticker) {
            draft.body = out.body;
            if (out.photos?.length) draft.photos = out.photos;
            else if (out.gif) draft.gif = out.gif;
            draft.reply ??= out.reply;
            if (out.effect && !/^effect-/.test(String(error))) draft.effect ??= out.effect;
            mailbox.outbox[at] = (mailbox.outbox[at] ?? []).filter(item => item !== out);
          } else {
            // Try again sends it once however it went, so no "refresh first" here.
            out.failed = problem(error === 'unconfirmed' ? 'offline' : error);
            // Try again sends it without an effect that isn't yours.
            if (/^effect-/.test(String(error))) out.effect = undefined;
          }
          if (draft) draft.issue = out.failed ?? problem(error);
        }
      }
    } finally { if (at) flushing.delete(at); }
  }

  function retry(local: number) {
    const out = mailbox.outbox[key]?.find(item => item.local === local);
    if (!out?.failed) return;
    out.failed = undefined;
    if (drafts[key]) drafts[key].issue = '';
    void flush(key);
  }
  function discard(local: number) {
    const list = mailbox.outbox[key];
    if (list) mailbox.outbox[key] = list.filter(item => item.local !== local || !item.failed);
  }

  // Shown in the open chat after what Orien Network sent, until the chat shows it.
  // One the chat shows already, but whose receipt isn't back, is left out:
  // a newer message of yours that says the same, each one standing for one.
  const sending = $derived.by(() => {
    const list = mailbox.outbox[key];
    if (!list?.length || !page || !viewer) return [];
    const last = page.messages.at(-1)?.id ?? 0;
    const claimed = new Set<number>();
    const mine = (m: Message) => m.mine ?? (m.sender ?? m.author?.id) === viewer;
    const author = page.you ?? inbox?.room.you;
    return list.filter(out => {
      if (out.id != null) return out.id > last;
      const twin = page!.messages.find(m => m.id > out.after && !claimed.has(m.id) && mine(m) && m.body === out.body &&
        !!m.gif === !!out.gif && !!m.pictures?.length === !!out.photos?.length && (m.sticker?.mood ?? '') === (out.sticker ?? ''));
      if (twin) claimed.add(twin.id);
      return !twin;
    }).map(out => ({ message: outgoingMessage(out, viewer!, author), failed: out.failed }));
  });
  // Once the chat shows as far as a message's id, it's there: it leaves the outbox.
  $effect(() => {
    const list = mailbox.outbox[key];
    const last = page?.messages.at(-1)?.id;
    if (!list?.length || last == null) return;
    untrack(() => {
      const kept = list.filter(out => out.id == null || out.id > last);
      if (kept.length !== list.length) mailbox.outbox[key] = kept;
    });
  });
  const inFlight = (name: string) => !!mailbox.outbox[name]?.some(out => out.id == null && !out.failed);

  // What's written, or with a mood, one Orien sticker on its own (the words stay in the draft).
  // It shows in the chat at once, dimmed until Orien Network has it. Edits and
  // shouts wait for Orien Network instead: an edit changes a message already
  // there, and a shout that can't start sends nothing.
  async function send(sticker?: StickerMood) {
    const draft = drafts[key];
    const target = active;
    if (!client || !viewer || !target || !page || !draft || (sticker ? draft.sending || !!draft.edit : !validDraft(draft, key === 'room')) ||
      target.blocked || page.conversation?.blocked || (key === 'room' && (!page.you?.verified || page.you.banned))) return;
    const shouting = key === 'room' && !!draft.shout && !draft.edit && !sticker;
    const after = page.messages.at(-1)?.id ?? 0;
    const mine = (m: Message) => m.mine ?? (m.sender ?? m.author?.id) === viewer;
    const lastSticker = sticker ? [...page.messages].reverse().find(m => mine(m) && !!m.sticker)?.sticker : undefined;
    if (!draft.edit && !shouting && (!sticker || lastSticker)) {
      const parts = sticker ? [outgoingSticker(target.chat, draft, after, sticker, lastSticker)] : outgoingParts(target.chat, draft, after, key === 'room');
      if (!parts.length) return;
      // The box is free again at once. A sticker leaves what's written there.
      if (!sticker) { draft.body = ''; draft.photos = []; draft.gif = undefined; draft.effect = undefined; }
      draft.reply = undefined;
      draft.issue = '';
      mailbox.outbox[key] = [...(mailbox.outbox[key] ?? []), ...parts];
      void flush(key);
      return;
    }
    const edited = sticker ? undefined : draft.edit?.id;
    let sentKey = key;
    const version = session;
    const current = () => !disposed && session === version && drafts[sentKey] === draft;
    const sent = (chat: Chat, bot: string | boolean | undefined, id: number, receipt: Receipt, effect?: string) => {
      if (!current()) return;
      // Sent as a shout: it's on top of the group chat now. An older Market
      // sent it as a normal message; so does one where someone else's shout
      // started a moment before, and no Rays were taken.
      if (shouting) {
        if (!('shout' in receipt)) draft.issue = notOpen;
        else if (receipt.shout) shouted(receipt.shout);
        else draft.issue = 'Someone else’s shout started just before yours. Your message went out as usual, and no Rays were taken.';
      }
      afterSend(sentKey, chat, { ...receipt, id, bot }, effect);
      sentKey = chatKey(chat);
    };
    draft.sending = true;
    draft.issue = '';
    try {
      if (sticker) await deliverSticker(client, viewer, target.chat, draft, sticker, current, sent);
      else await deliver(client, viewer, target.chat, draft, current, sent);
    } catch (error) {
      if (current() && !expired(error)) {
        draft.issue = problem(error);
        // Nothing was sent. The words stay; a shout that can't start now leaves shout mode.
        if (shouting && /^(shout-|rays-cant$)/.test(String(error))) draft.shout = undefined;
      }
    } finally {
      draft.sending = false;
      if (current()) {
        ++inboxVersion;
        busy = false;
        if (key === sentKey) void loadThread(false, edited);
        void refresh(false);
      }
    }
  }

  export function keyboard(event: KeyboardEvent) {
    if (panel) return;
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      if (narrow) choose();
      void tick().then(() => chats?.search());
    } else if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'f') {
      event.preventDefault();
      if (conversation) void conversation.find();
      else chats?.search();
    } else if (event.key === 'Escape') {
      if (!(conversation ?? channel)?.escape() && !chats?.escape()) {
        if (narrow && selected) choose();
        else exit();
      }
    }
  }

  onMount(() => {
    void refresh();
    const poll = () => {
      // Visible is enough: a second screen keeps updating without focus.
      // Not while a message here is on its way: a read can't show it twice.
      if (document.hidden || !inbox || loading || loadingOlder || drafts[key]?.sending || inFlight(key)) return;
      void loadThread();
    };
    const threadTimer = setInterval(poll, 4000);
    const inboxTimer = setInterval(() => {
      if (!document.hidden && inbox && !drafts[key]?.sending) void refresh(false);
    }, 10_000);
    window.addEventListener('focus', poll);
    return () => {
      disposed = true;
      mailbox.gifs.leaveView();
      mailbox.target = undefined;
      ++threadVersion; ++inboxVersion;
      pictures.clear();
      clearRobots();
      clearTimeout(botExpiry);
      clearInterval(threadTimer);
      clearInterval(inboxTimer);
      window.removeEventListener('focus', poll);
    };
  });
</script>

<svelte:window bind:innerWidth={width}/>
<div class="messages" style:--chat-text={settings.chatText}>
  <!-- iPhone: inside a conversation its own bar is the navigation bar. -->
  <header data-tauri-drag-region hidden={phone && narrow && !!selected}>
    {@render menu()}
    <h1><MessageCircle size={17}/>{t('Messages')}</h1>
    <div class="drag" data-tauri-drag-region></div>
    {#if inbox}
      <button class="icon" bind:this={sizer} title={t('Chat text size')} aria-label={t('Chat text size')}
        aria-expanded={sizing} onclick={() => sizing = !sizing}><TextSize size={18}/></button>
      {#if sizing && sizer}
        <div class="dropdown sizes" role="group" aria-label={t('Chat text size')} use:popup={{ trigger: sizer, close: () => sizing = false, align: 'end' }}>
          <span>{t('Chat text size')}</span>
          <ChatText/>
        </div>
      {/if}
      <button class="icon" title={t('Translate messages')} aria-label={t('Translate messages')}
        aria-pressed={translating} onclick={toggleTranslation}><Languages size={16}/></button>
    {/if}
    {@render banner?.(busy || loading, true)}
  </header>
  {#if issue}
    <div class="warning" role="status">{tr(issue)} <button class="action" disabled={busy} onclick={() => refresh()}>{t('Try again')}</button></div>
  {/if}
  {#if inbox && client}
    <main>
      {#if !narrow || !selected}
        <Chats bind:this={chats} {items} {viewer} {client} {picture} {choose} {groupMatch}
          profile={person => showPerson(person) || (panel = { kind: 'profile', person })} {drafts} {unread} {translated} muted={mailbox.muted} failure={expired} current={key}
          signIn={manageWallets}
          create={inbox.groupsOff ? undefined : () => panel = { kind: 'create' }}/>
      {/if}
      {#if active?.chat.kind === 'pet'}
        <Pet {act} {narrow} back={() => choose()} closed={!!inbox.petsOff} changed={petChanged}/>
      {:else if active?.chat.kind === 'announcements'}
        <Announcements bind:this={channel} {active} {act} {client} {picture} {narrow} {viewer} back={() => choose()}
          changed={announced} {posted} translated={threadTranslation}
          open={value => panel = value} bind:draft={drafts[key]!}/>
      {:else if active && page}
        {#key key}
          <Conversation bind:this={conversation} quick={inbox.room.reactions} {active} {viewer} you={inbox.room.you} {page} {read} {picture} {loading} {loadingOlder} {olderFailed} {act} {client}
            thinking={key === 'room' && !!botWait} translated={threadTranslation} {spoken} posts={id => linked[id]} {send} {narrow} back={() => choose()}
            {translating} translate={toggleTranslation} {effects}
            open={value => { if (value.kind === 'post' && openPost) openPost(value.id); else if (value.kind === 'profile' && showPerson(value.person)) return; else panel = value; }}
            muted={mailbox.muted} mute={() => mailbox.save(mailbox.read, !mailbox.muted)}
            older={() => loadThread(true)} bind:draft={drafts[key]!} reload={id => changed(false, undefined, id)} {shouted}
            outgoing={sending} {retry} {discard}/>
        {/key}
      {:else if !narrow || selected}
        <div class="empty">
          {#if selected}{#if loading}<Loading/>{:else}{t('Not available')}{/if}
          {:else}<MessageCircle size={30}/>{t('Pick a conversation to read it.')}{/if}
          {#if narrow}<button class="action" onclick={() => choose()}>{t('Back')}</button>{/if}
        </div>
      {/if}
    </main>
    {#if cards}<HoverCard/>{#if cards.dialog}{#key cards.dialog}<Dialog dialog={cards.dialog}/>{/key}{/if}{/if}
    <!-- What a profile card did, e.g. "Tip sent.", as on the Community page. -->
    {#if cards?.status}<Toast><div class="toast" role="status">{tr(cards.status)}</div></Toast>{/if}
    {#if panel}
      {#key panel}
        <Options {names} {panel} {active} {page} {owner} {viewer} {client} {act} {picture} {changed}
          close={() => panel = undefined} open={value => value.kind === 'profile' && showPerson(value.person) ? (panel = undefined) : (panel = value)}
          compose={person => choose(personRow(items, person))} draft={drafts[key]}
          focus={() => conversation?.focus()}
          pet={inbox.pet} sticker={mood => conversation?.sticker(mood)}
          shop={openShop && (() => { panel = undefined; openShop('Stickers'); })}
          adopt={inbox.petsOff ? undefined : () => void navigate({ pet: true })}/>
      {/key}
    {/if}
  {:else if !issue}
    <div class="empty" role="status">{#if client}<Loading/>{:else}{t('Not available')}{/if}</div>
  {/if}
</div>

<style>
  .messages { height: 100%; display: flex; flex-direction: column; }
  header, h1, .warning { display: flex; align-items: center; gap: 10px; }
  header[hidden] { display: none; }
  header { min-height: 50px; padding: 0 20px 0 var(--traffic, 26px); border-bottom: 1px solid var(--stroke); }
  .sizes { width: 240px; padding: 10px; font-size: 13px; }
  .sizes > span { display: block; padding: 0 4px 8px; color: var(--dim); }
  .drag { flex: 1; align-self: stretch; }
  h1 { font-size: 13px; font-weight: 540; }
  .warning { color: var(--dim); font-size: 12px; padding: 10px; justify-content: center; border-bottom: 1px solid var(--stroke); }
  .messages > :is(.warning, main, .empty) { margin-left: var(--inset, 0px); }
  .toast { width: fit-content; border: 1px solid var(--stroke); background: var(--rail); box-shadow: 0 4px 15px #0003; border-radius: 7px; padding: 9px 14px; }
  :global(.phone) .toast { position: fixed; bottom: calc(16px + env(safe-area-inset-bottom)); left: 16px; right: 16px; margin: 0 auto; text-align: center; border-radius: 12px; padding: 10px 16px; z-index: 40; }
  /* Larger words get a wider list, up to about a third more. */
  main { display: grid; grid-template-columns: min(42vw, clamp(260px, 24vw, 350px) * (.6 + .4 * var(--chat-text, 1))) minmax(0, 1fr); flex: 1; min-height: 0; }
  @media (max-width: 700px) {
    main { grid-template-columns: minmax(0, 1fr); }
    header { padding: 0 10px; gap: 5px; }
  }
</style>
