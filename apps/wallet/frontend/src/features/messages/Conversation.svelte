<script lang="ts">
  import UserLabel from './UserLabel.svelte';
  import Ray from '../../components/Ray.svelte';
  import { useWalletSettings } from '../settings/navigation.ts';
  import { rests } from '../looks/rest.ts';
  import { onMount, tick, untrack } from 'svelte';
  import { readingPosition } from './scroll.ts';
  import { reaches } from './leftOff.ts';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import MessageTools from './MessageTools.svelte';
  import More from '@lucide/svelte/icons/ellipsis';
  import Back from '@lucide/svelte/icons/chevron-left';
  import Bell from '@lucide/svelte/icons/bell';
  import BellOff from '@lucide/svelte/icons/bell-off';
  import Down from '@lucide/svelte/icons/arrow-down';
  import Up from '@lucide/svelte/icons/arrow-up';
  import Languages from '@lucide/svelte/icons/languages';
  import Users from '@lucide/svelte/icons/users';
  import UserIcon from '@lucide/svelte/icons/user';
  import Ban from '@lucide/svelte/icons/ban';
  import Settings from '@lucide/svelte/icons/settings-2';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Megaphone from '@lucide/svelte/icons/megaphone';
  import Official from '@lucide/svelte/icons/badge-check';
  import Modal from '../../components/Modal.svelte';
  import { phone } from '../../platform.ts';
  import { display } from '../../preferences.svelte.ts';
  import { chatEntries, mentionsOf, problem, resetEdit, type Effects, type Panel } from './model.ts';
  import { chatKey, isFounder, isOrienBot, messageText, moderatorTag, type Act, type Action, type Envelope, type Draft, type Message, type Messenger, type Person, type SharedPost, type Shout, type ShoutInfo, type Thread, type ThreadRow } from '../../services/messages.ts';
  import Avatar from './Avatar.svelte';
  import Picture from './Picture.svelte';
  import { SHOUT_MINUTES, shoutClock, shoutPrice, shoutProblem, shoutRays } from './shout.ts';
  import { beatOf, bubbleOf, frameOf, named, sendOf } from '../looks/looks.ts';
  import { firstPlay, playSendEffect, SendWatch } from '../looks/sendEffects.ts';
  import Rain from '../looks/Rain.svelte';
  import Sign from '../looks/Sign.svelte';
  import { lookOf as known } from '../looks/known.svelte.ts';
  import Composer from './Composer.svelte';
  import Found from './Found.svelte';
  import { searchWords } from './search.ts';
  import { captionOf, sharedPiece } from '../collectables/share.ts';
  import { isChart } from '../exchange/chartPicture.ts';
  import { sharedVideo } from '../orientube/share.ts';
  import { sharedOffer } from '../exchange/share.ts';
  import { sharedApp } from '../apps/share.ts';
  import { linkedPost } from '../community/postLink.ts';
  import type { MessageTarget } from './mailbox.svelte.ts';
  import Content from './Content.svelte';
  import Wins from './Wins.svelte';
  import { emojiCount } from './model.ts';
  import { crewInviteIn } from '../crew/crew.ts';
  import { feed as feedContext } from '../community/feed.svelte.ts';
  import { superBurst } from '../../components/superBurst.ts';
  import { ReactionTaps } from '../../services/reactionTaps.ts';
  import { boosted, learnRays, superChip, superProblem, superTitle, type Place } from '../looks/supers.svelte.ts';
  import { isMood, type StickerMood } from '../pets/stickers.ts';

  let { active, viewer, you, quick, page, read, picture, loading, loadingOlder, olderFailed, older, draft = $bindable(), send,
    muted, mute, back, open, narrow, thinking, client, act, reload, translated, spoken, posts, translating, translate, shouted, effects,
    outgoing = [], retry, discard, left, found, seenLeft, dismiss, catchUp, reach, onward, newest, keep }: {
    /** The group chat's last message read before this visit, when enough was missed. `found` once its line has been on screen. */
    left?: number; found: boolean; seenLeft: () => void; dismiss: () => void;
    /** Loads the chat around `left`, then what follows it, and goes back to the newest messages. */
    catchUp: () => Promise<void>;
    /** Loads the chat back to a message that isn't loaded, if it's still there. */
    reach: (id: number) => Promise<void>;
    onward: () => Promise<void>; newest: () => void;
    /** Keeps the place of someone still catching up, for their next visit. */
    keep: (id?: number) => void;
    /** Your messages on their way, drawn after the chat's own until it shows them. */
    outgoing?: { message: Message; failed?: string }[];
    retry?: (local: number) => void; discard?: (local: number) => void;
    translating?: boolean; translate?: () => void;
    /** A shout started or ended here, to show at once. */
    shouted: (shout: Shout | null) => void;
    /** Send effects for the composer's picker, where the Rays shop can be asked. */
    effects?: Effects;
    thinking: boolean; muted: boolean; mute: () => void; back: () => void; narrow: boolean; client: Messenger; act: Act;
    reload: (id?: number) => Promise<void>; open: (panel: Panel) => void;
    translated: (id: number) => string | null | undefined;
    /** A shared meme's captions in your language, by its post, once the Market has them. */
    spoken?: (post: number) => string | null | undefined;
    /** A Community post someone sent as a link, once it's looked up. */
    posts?: (id: number) => SharedPost | undefined;
    active: ThreadRow; viewer: number | null; quick?: string[]; page: Thread; picture: Messenger['picture'];
    /** When the last read of this chat that worked was asked for, 0 before one has. */
    read: number;
    /** Your own name and picture. A direct chat page carries only your account id. */
    you?: Person | null;
    loading: boolean; loadingOlder: boolean; olderFailed: boolean; older: () => Promise<void>; draft: Draft;
    /** Sends the draft, or with a mood, one Orien sticker. */
    send: (sticker?: StickerMood) => void;
  } = $props();
  // Crew invite links show as a card outside the bubble where Community is signed in.
  const community = (() => { try { return feedContext(); } catch { return undefined; } })();
  const crewCards = !!community;
  const manageWallets = useWalletSettings();
  const { t, tr, format, lookName, settings } = display();
  const room = $derived(active.chat.kind === 'room');
  const group = $derived(active.chat.kind === 'group');
  // Where this chat's reactions are, for telling super reactions apart.
  const place = $derived<Place>(room ? 'room' : group ? 'group' : 'dm');
  // Whom @ can name in a group, and whom its messages name when they don't say.
  const members = $derived(group ? page.members : undefined);
  // Direct chat messages name only their sender's id: the other side's face comes from the chat itself.
  const peer = $derived<Person | undefined>(active.peer ? { id: active.peer, name: active.name, picture: active.picture } : undefined);
  let headingWidth = $state(0);
  const here = $derived(page.here?.people ?? []);
  const count = $derived(Math.max(page.here?.count ?? 0, here.length));
  const limit = $derived(headingWidth >= 640 ? 6 : headingWidth >= 540 ? 3 : 2);
  // A single extra face takes the same space as a +1 button.
  const faces = $derived(here.slice(0, count === limit + 1 ? count : limit));
  const showCount = $derived(headingWidth >= 540 && faces.length > 0);
  const allowed = $derived(!!viewer && !active.blocked && !page.conversation?.blocked &&
    (!room || (!!page.you?.verified && !page.you.banned)));
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));
  const calendar = $derived(new Intl.DateTimeFormat(settings.language, { weekday: 'short', month: 'short', day: 'numeric', year: 'numeric' }));
  let composer = $state<Composer>();
  const originals = $state<Record<number, boolean>>({});

  // Older quotes carry just a username. Reuse people already in this
  // conversation without a profile request per reply.
  const authors = $derived.by(() => {
    const people = new Map<string, Person>();
    for (const { author } of page.messages) if (author) people.set(author.name, author);
    for (const person of page.members ?? []) people.set(person.name, person);
    for (const person of here) people.set(person.name, person);
    if (active.peer) people.set(active.name, { id: active.peer, name: active.name, picture: active.picture });
    if (page.you) people.set(page.you.name, page.you);
    return people;
  });

  /** This chat as Messages opens it again: the group chat at one message, which has no number while it's being sent. */
  function targetOf(message: number): MessageTarget | undefined {
    const chat = active.chat;
    if (chat.kind === 'room') return { room: Math.max(0, message) };
    if (chat.kind === 'group') return { group: chat.id };
    if (chat.kind === 'direct') return { conversation: chat.id };
    return chat.kind === 'person' ? { person: { id: chat.id, name: chat.name, picture: active.picture } } : undefined;
  }

  const linkedIn = (m: Message) => community && (!m.kind || m.kind === 'text') && !m.post && !m.envelope && !m.gif && !m.pictures?.length && !m.sticker ? linkedPost(m.body) : undefined;

  function quoteText(quote: { id: number; body: string; kind?: string }) {
    if (quote.kind === 'deleted') return t('message removed');
    const text = (!originals[quote.id] && translated(quote.id)) || quote.body;
    const tube = sharedVideo(quote.body), piece = sharedPiece(quote.body), offer = sharedOffer(quote.body), post = linkedPost(quote.body), mini = sharedApp(quote.body);
    if (offer) return captionOf(offer, text) || t('Shared an Exchange offer');
    if (mini) return captionOf(mini, text) || t('Shared an app');
    if (post) return captionOf(post, text) || t('Shared a post');
    return tube ? captionOf(tube, text) || t('OrienTube video') : piece ? captionOf(piece, text) || t('Shared a collectable') : text;
  }

  let issue = $state('');
  let due = $state(false);
  let available = $state.raw<Envelope[]>([]);
  let updating = $state(false);
  let tapped = $state<number>();
  const typing = $derived(Array.isArray(page.typing) ? page.typing.filter(p => p.id !== viewer).map(p => p.name).join(', ') :
    page.typing ? active.name : '');
  // The group chat's shout, pinned on top while it lasts. It counts down from
  // the seconds the Market gave with each read, never against this clock.
  let seenShout: { shout: Shout; at: number } | undefined;
  const live = $derived.by(() => {
    const shout = room ? page.shout : undefined;
    if (!shout?.message) return undefined;
    if (seenShout?.shout !== shout) seenShout = { shout, at: Date.now() };
    return seenShout;
  });
  let now = $state(Date.now());
  $effect(() => {
    if (!live) return;
    now = Date.now();
    const timer = setInterval(() => now = Date.now(), 500);
    return () => clearInterval(timer);
  });
  // Ended here: gone at once, before the next read says so.
  let ended = $state<number>();
  const shoutLeft = $derived(live ? live.shout.left - (now - live.at) / 1000 : 0);
  const shout = $derived(live && shoutLeft > 0 && live.shout.id !== ended ? live.shout : undefined);
  const shoutLength = $derived(shout ? Math.max(shout.ends - shout.started, shout.left, 1) : 1);
  // What a shout costs you, and for how long, once the Market says.
  let shoutInfo = $state.raw<ShoutInfo>();
  const shoutCost = $derived(shoutRays(shoutInfo));
  const shoutMinutes = $derived(shoutInfo?.minutes || SHOUT_MINUTES);
  let confirm = $state.raw<{ kind: 'end'; shout: Shout } | { kind: 'shout'; message: Message }>();
  let confirming = $state(false);
  let confirmIssue = $state('');
  const shoutWords = (message: Message) =>
    message.kind === 'deleted' ? '' : (!originals[message.id] && translated(message.id)) || message.body;

  function showShout() {
    const id = shout?.message.id;
    if (id != null && page.messages.some(m => m.id === id)) void jump(id);
  }
  function closeConfirm() {
    if (confirming) return;
    confirm = undefined;
    confirmIssue = '';
  }
  async function endShout(live: Shout) {
    confirming = true;
    confirmIssue = '';
    try {
      await act({ kind: 'shoutend' });
      ended = live.id;
      confirm = undefined;
      shouted(null);
    } catch (error) { confirmIssue = problem(error); }
    finally { confirming = false; }
    void reload();
  }
  async function shoutMessage(message: Message) {
    confirming = true;
    confirmIssue = '';
    try {
      const result = await act({ kind: 'shoutmessage', id: message.id });
      confirm = undefined;
      if (result?.shout) shouted(result.shout);
      void reload();
    } catch (error) { confirmIssue = shoutProblem(error); }
    finally { confirming = false; }
  }

  onMount(() => {
    if (!viewer || !room) return;
    if (allowed) void act({ kind: 'shout' }).then(info => shoutInfo = info).catch(() => {});
    const check = () => {
      if (document.hidden) return;
      void act({ kind: 'envelopes' }).then(result => available = result.envelopes).catch(() => {});
      if (allowed) void act({ kind: 'wheel' }).then(result => due = result.can_spin).catch(() => {});
    };
    check();
    const timer = setInterval(check, 30_000);
    return () => clearInterval(timer);
  });
  // iPhone: the bar keeps only Back, the title and one More button; the rest
  // (search, translation, members, mute, bans, options) is in this sheet.
  let sheet = $state(false);
  function fromSheet(action: () => void) { sheet = false; action(); }
  let searchInput = $state<HTMLInputElement>();
  let log = $state<HTMLDivElement>();
  let finding = $state(false);
  let term = $state('');
  let pinned = $state(true);
  // The transcript height the ResizeObserver last saw. A scroll event can run
  // first after a resize (a shout bar appearing, the composer shrinking), and
  // its numbers then look like the reader scrolled up when nobody did.
  let seenHeight = 0;
  // Where bottom() last left the reader. Only scrolling above it lets go of
  // the newest message: a late image, GIF, sticker or card that grows the
  // transcript before our own scroll event arrives must not count as the
  // reader scrolling up.
  let pinnedTop = 0;
  // Mount older rows in small groups, independently of the server's page size.
  const batch = 20;
  // What it finds shows over the messages (Found), which stay as they were.
  const query = $derived(searchWords(term).length > 0);
  let foundList = $state<Found>();
  let foundCount = $state('');
  let reaching = $state<number>();
  const mine = (message: Message) => message.mine ?? (!!viewer && (message.sender ?? message.author?.id) === viewer);
  const author = (message: Message) => mine(message) ? t('You') : message.author?.name ?? active.name;
  // What the writer wears from the Rays shop; a direct chat sends both sides' looks once.
  // Yours is the one you wear now (it changes at once in the shop); anyone's
  // missing from the page is the one last seen elsewhere.
  const lookOf = (message: Message) => {
    const own = mine(message);
    const id = own ? (page.me ?? viewer) : (message.sender ?? message.author?.id ?? page.conversation?.with);
    const now = own && id ? known({ id }) : undefined;
    if (now !== undefined) return now;
    return message.author?.look ?? page.looks?.[String(id)] ?? (id || message.author ? known({ id, name: message.author?.name }) : undefined);
  };
  // The lucky wheel skin you wear, for the wins card's "Spin yours".
  const wheelSkin = $derived(viewer ? known({ id: page.me ?? viewer })?.wheel : undefined);
  // The person a direct chat is with.
  const peerLook = $derived(active.peer ? page.looks?.[String(active.peer)] ?? known({ id: active.peer, name: active.name, look: active.look }) : undefined);
  const results = $derived(outgoing.length ? [...page.messages, ...outgoing.map(out => out.message)] : page.messages);
  const going = $derived(new Map(outgoing.map(out => [out.message.id, out])));
  // Keep a stable first ID, so incoming messages never push older rows out.
  let firstId = $state(untrack(() => (results.at(-100) ?? results[0])?.id));
  const start = $derived(firstId == null ? 0 : Math.max(0, results.findIndex(m => m.id >= firstId!)));
  const visible = $derived(start ? results.slice(start) : results);
  // Messages, with the lucky wheel's wins gathered by quarter hour,
  // and the line where the reader left off.
  const entries = $derived(chatEntries(visible, left != null && reaches(page, left) ? left : undefined));

  // Send effects. When a message with one lands while this chat is open, it
  // plays over the chat from that message. Opening a chat, or coming back to
  // the app, plays nothing: effects are for whoever has the chat on screen
  // when they arrive (SendWatch). Each plays
  // once on this device (firstPlay), and never more than one at a time. Its
  // tag under the message plays it again.
  const chatId = untrack(() => chatKey(active.chat));
  /** How long your own supernova waits for its message to show. */
  const SENT_WAIT = 15_000;
  let pane = $state<HTMLElement>();
  let foot = $state<HTMLElement>();
  const watch = new SendWatch();
  const effectOf = (message: Message) => message.kind === 'deleted' ? undefined : sendOf(message.effect);
  function play(message: Message) {
    const kind = effectOf(message)?.send;
    if (!kind || !pane) return;
    // From its bubble while that's in sight, otherwise from the chat as a whole.
    const bubble = log?.querySelector('article[data-id="' + message.id + '"] .bubble');
    const box = bubble?.getBoundingClientRect(), view = log?.getBoundingClientRect();
    const seen = box && view && box.bottom > view.top && box.top < view.bottom;
    void playSendEffect(kind, pane, seen ? bubble : null);
  }
  function landed(messages: Message[]) {
    let chosen: Message | undefined;
    for (const message of messages) {
      if (message.id > 0 && effectOf(message) && firstPlay(chatId + ':' + message.id)) chosen = message;
    }
    if (chosen) { const message = chosen; void tick().then(() => play(message)); }
  }
  $effect(() => {
    const asked = read;
    if (!asked) return;
    untrack(() => {
      if (document.hidden) return;
      const since = watch.saw(chatId, page.messages.at(-1)?.id ?? 0, asked);
      if (since !== undefined) landed(page.messages.filter(message => message.id > since));
    });
  });
  $effect(() => {
    const moved = () => watch.moved();
    document.addEventListener('visibilitychange', moved);
    return () => document.removeEventListener('visibilitychange', moved);
  });
  /** Your own message, just sent with an effect: it plays from the message as
   *  soon as it shows, or from the box it was sent from if the chat hasn't
   *  shown it in a couple of seconds. A supernova goes off behind its
   *  message, so it never plays from the box: the chat only shows the message
   *  after reading its messages again, which can take a few seconds, so it
   *  waits for it, and plays over the chat as a whole if it never shows. */
  export function sent(effect: string, id: number) {
    const kind = sendOf(effect)?.send;
    if (!kind || !pane || !firstPlay(chatId + ':' + id)) return;
    const started = performance.now();
    let last = Date.now();
    const look = () => {
      // The window was put away while this waited: it isn't played on the way back.
      if (!pane?.isConnected || Date.now() - last > 5000) return;
      last = Date.now();
      const bubble = log?.querySelector('article[data-id="' + id + '"] .bubble');
      // A frame more, so the chat has scrolled the new message into sight.
      if (bubble) requestAnimationFrame(() => {
        if (!bubble.isConnected || !pane) return;
        // A supernova out of sight (you'd scrolled up) plays over the chat as a whole.
        const box = bubble.getBoundingClientRect(), view = log?.getBoundingClientRect();
        const seen = view && box.bottom > view.top && box.top < view.bottom;
        void playSendEffect(kind, pane, seen || kind !== 'supernova' ? bubble : null);
      });
      else if (kind !== 'supernova' && performance.now() - started > 2500) void playSendEffect(kind, pane!, foot?.querySelector('.editor') ?? foot ?? null);
      else if (performance.now() - started > SENT_WAIT) void playSendEffect(kind, pane!, null);
      else requestAnimationFrame(look);
    };
    look();
  }

  export function focus() { composer?.focus(); }
  /** Sends an Orien sticker from the picker, and shows the newest messages, as sending words does. */
  export function sticker(mood: StickerMood) {
    if (!allowed || draft.sending || draft.edit) return;
    closeSearch();
    bottom();
    send(mood);
  }
  export async function find(search?: string) {
    if (search !== undefined) term = search;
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
    if (tapped != null) tapped = undefined;
    else if (finding) closeSearch();
    else return composer?.escape() ?? false;
    return true;
  }

  function reply(message: Message) {
    if (draft.sending) return;
    tapped = undefined;
    resetEdit(draft);
    draft.reply = { id: message.id, author: mine(message) ? t('yourself') : author(message), body: messageText(message, t) };
    composer?.focus();
  }

  async function change(action: Extract<Action, { kind: 'remove' | 'ban' }>) {
    if (updating) return;
    tapped = undefined;
    updating = true;
    issue = '';
    try {
      await act(action);
      if (action.kind === 'remove') {
        if (draft.edit?.id === action.id) resetEdit(draft);
        if (draft.reply?.id === action.id) draft.reply = undefined;
      }
      await reload(action.kind === 'ban' ? undefined : action.id);
    } catch (error) { issue = superProblem(error, format) ?? problem(error); }
    finally { updating = false; }
  }

  // Reactions show as you tap them, until a read has the Market's own count.
  const taps = new ReactionTaps();
  let tapTurn = $state(0);
  $effect(() => {
    const asked = read, messages = page.messages;
    untrack(() => {
      taps.landed(asked, id => {
        const message = messages.find(m => m.id === id);
        return message && (message.reactions ?? []);
      });
      tapTurn++;
    });
  });
  async function toggle(message: Message, emoji: string) {
    if (updating) return;
    tapped = undefined;
    issue = '';
    const chat = active.chat;
    const sent = taps.tap(message.id, emoji, message.reactions ?? [], () => act({ kind: 'react', chat, id: message.id, emoji }));
    tapTurn++;
    if (!sent) return;
    try { await sent; }
    catch (error) { issue = superProblem(error, format) ?? problem(error); }
    tapTurn++;
    await reload(message.id);
  }

  // Super reactions the Market has taken, shown (and bursting) until the
  // chat reloads with its own count. Never before: they cost Rays.
  const boosting = $state<Record<string, true>>({});
  const chips = (message: Message) => {
    void tapTurn;
    let list = taps.show(message.id, message.reactions ?? [], page.you?.name ?? you?.name);
    for (const name of Object.keys(boosting)) {
      const [id, emoji] = [Number(name.slice(0, name.indexOf(':'))), name.slice(name.indexOf(':') + 1)];
      if (id === message.id && !list.some(chip => chip.emoji === emoji && chip.super_me)) list = boosted(list, emoji, page.you?.name ?? you?.name);
    }
    return list;
  };
  // Your own super reaction stays: picking it again plays its burst here instead.
  function replay(message: Message, emoji: string) {
    const chip = log?.querySelector('article[data-id="' + message.id + '"] [data-zoom-emoji="' + CSS.escape(emoji) + '"]');
    if (chip) superBurst(chip);
  }
  function react(message: Message, emoji: string, boost: boolean) {
    if (message.reactions?.some(chip => chip.emoji === emoji && chip.super_me)) {
      tapped = undefined;
      replay(message, emoji);
    } else if (boost) void superReact(message, emoji);
    else void toggle(message, emoji);
  }
  async function superReact(message: Message, emoji: string) {
    if (updating) return;
    tapped = undefined;
    updating = true;
    issue = '';
    const name = message.id + ':' + emoji;
    try {
      await taps.idle(message.id, emoji);
      const answer = await act({ kind: 'react', chat: active.chat, id: message.id, emoji, super: true });
      taps.forget(message.id, emoji);
      boosting[name] = true;
      if (typeof answer.balance === 'number') {
        learnRays({ balance: answer.balance });
        if (community?.rays) community.rays.balance = answer.balance;
      }
      await reload(message.id);
    } catch (error) {
      issue = superProblem(error, format) ?? problem(error);
    } finally {
      delete boosting[name];
      updating = false;
    }
  }

  function tap(event: PointerEvent) {
    if (event.pointerType === 'mouse' || !(event.target instanceof Element) || event.target.closest('button, a, [role="dialog"]')) return;
    const row = event.target.closest<HTMLElement>('article[data-id]');
    const id = row ? Number(row.dataset.id) : undefined;
    tapped = tapped === id ? undefined : id;
  }

  export async function jump(id: number) {
    if (reaching !== undefined) return;
    let index = page.messages.findIndex(m => m.id === id);
    if (index === -1 && (room || group)) {
      reaching = id;
      issue = '';
      try { await reach(id); }
      catch (error) { if (error !== 'locked') issue = problem(error); return; }
      finally { reaching = undefined; }
      index = page.messages.findIndex(m => m.id === id);
    }
    if (index === -1) { issue = 'This message is outside the loaded history.'; return; }
    closeSearch();
    // Hold this place, also where newer messages are still to load.
    pinned = false;
    measureShift = undefined;
    if (index < start || page.ahead) firstId = page.messages[Math.max(0, index - 15)]?.id;
    await tick();
    const row = log?.querySelector('[data-id="' + id + '"]');
    row?.scrollIntoView({ block: 'center' });
    scrolled();
    row?.animate([{ background: 'var(--selected)' }, { background: 'transparent' }], 1300);
  }
  const official = $derived(active.chat.kind === 'direct' && isOrienBot(active.name));
  function details() {
    if (room) open({ kind: 'here' });
    else if (group) open({ kind: 'members' });
    else if (active.peer) open({ kind: 'profile', person: { name: active.name, id: active.peer, picture: active.picture, bot: official || undefined } });
  }

  let measureShift: ReturnType<typeof readingPosition>;
  let waiting = $state(false);

  function bottom() {
    if (page.ahead) {
      newest();
      firstId = (results.at(-100) ?? results[0])?.id;
    }
    pinned = true;
    if (chasing) keepReading();
    measureShift = undefined;
    if (!log) return;
    log.scrollTop = log.scrollHeight;
    pinnedTop = log.scrollTop;
  }

  async function earlier(retry = false) {
    if (!start) {
      if (loadingOlder || (olderFailed && !retry) || (!room && !group) || !page.more || !page.messages.length) return;
      // Don't replace an in-flight live update with a history request.
      if (loading) { waiting = true; return; }
      await older();
      await tick();
      if (!log || !nearTop(log) || !start) return;
    }
    firstId = results[Math.max(0, start - batch)]?.id;
    // Commit the offset before the next trackpad scroll event can arrive.
    await tick();
    if (log && !pinned) keepPlace(log);
  }

  function keepPlace(box: HTMLDivElement) {
    const delta = measureShift?.() ?? 0;
    if (delta) box.scrollTop += delta;
    measureShift = readingPosition(box);
  }

  function nearTop(box: HTMLElement) {
    return box.scrollTop < Math.max(300, box.clientHeight);
  }

  function scrolled() {
    if (!log || !log.clientHeight) return;
    if (left != null && !found) lookLeft();
    if (pinned && log.clientHeight !== seenHeight) { seenHeight = log.clientHeight; return; }
    if (pinned && log.scrollTop >= pinnedTop - 1) { bottom(); waiting = false; return; }
    if (!pinned) keepPlace(log);
    const below = log.scrollHeight - log.scrollTop - log.clientHeight;
    pinned = !page.ahead && below < 80;
    if (page.ahead && below < Math.max(600, log.clientHeight)) void onward();
    if (chasing) keepReading();
    if (pinned) measureShift = undefined;
    else if (!measureShift) measureShift = readingPosition(log);
    if (!pinned && nearTop(log)) void earlier();
    else waiting = false;
  }

  // Left open, a chat grows with every message that comes in. While the reader
  // is at the newest, rows far above are let go; scrolling up draws them again.
  $effect(() => {
    if (pinned && entries.length > 200) firstId = entries.at(-100)!.id;
  });

  $effect(() => {
    if (waiting && !loading) {
      waiting = false;
      untrack(() => { if (log && nearTop(log)) void earlier(); });
    }
  });

  // A chat opens at its newest message.
  $effect(() => untrack(bottom));

  // Where the reader left off: a button over the messages while that point is
  // above, and a line at it.
  let line = $state<HTMLElement>();
  let above = $state(false);
  let jumping = $state(false);
  // Catching up since the jump, until the newest message is reached.
  let chasing = false;
  let settle: ReturnType<typeof setTimeout> | undefined;
  let noting: ReturnType<typeof setTimeout> | undefined;
  export const atNewest = () => pinned;

  function lookLeft() {
    if (!log?.clientHeight || left == null || found) { above = false; return; }
    const top = log.getBoundingClientRect().top;
    const box = line?.getBoundingClientRect();
    // Not drawn: it's further up, unless nothing came after it.
    above = box ? box.bottom <= top : page.messages.some(m => m.id > left!);
    const seen = () => { const at = line?.getBoundingClientRect(); return !!at && !!log && at.bottom > log.getBoundingClientRect().top && at.top < log.getBoundingClientRect().bottom; };
    // In sight for a moment, not just while the chat opens and its pictures arrive.
    if (seen()) settle ??= setTimeout(() => { settle = undefined; if (seen()) seenLeft(); }, 800);
  }
  $effect(() => { void [left, found, entries]; untrack(() => void tick().then(lookLeft)); });

  async function jumpLeft() {
    if (jumping || left == null) return;
    jumping = true;
    issue = '';
    try {
      await catchUp();
      const index = page.messages.findIndex(m => m.id > left!);
      if (index < 0) { dismiss(); return; }
      pinned = false;
      measureShift = undefined;
      firstId = page.messages[Math.max(0, index - 15)]?.id;
      await tick();
      if (!log || !line) return;
      log.scrollTop += line.getBoundingClientRect().top - log.getBoundingClientRect().top - log.clientHeight * .25;
      chasing = true;
      seenLeft();
      scrolled();
    } catch (error) { if (error !== 'locked') issue = problem(error); }
    finally { jumping = false; }
  }

  function keepReading() {
    clearTimeout(noting);
    if (pinned) { chasing = false; keep(); return; }
    noting = setTimeout(() => {
      if (!log) return;
      const end = log.getBoundingClientRect().bottom;
      const rows = [...log.querySelectorAll<HTMLElement>('[data-id]')].reverse();
      const last = rows.find(row => row.getBoundingClientRect().bottom <= end + 1);
      if (last && Number(last.dataset.id) > 0) keep(Number(last.dataset.id));
    }, 300);
  }
  onMount(() => () => { clearTimeout(settle); clearTimeout(noting); });
  // The end of a stretch can come into sight while a read is on its way.
  $effect(() => {
    if (loading || !page.ahead) return;
    untrack(() => { if (log && !pinned && log.scrollHeight - log.scrollTop - log.clientHeight < Math.max(600, log.clientHeight)) void onward(); });
  });

  function follow(box: HTMLDivElement) {
    const list = box.firstElementChild as HTMLElement;
    // ResizeObserver runs before paint. Compensate only for changes above
    // the reader, including late media and translations, not new messages below.
    const observer = new ResizeObserver(() => {
      if (!box.clientHeight) return;
      seenHeight = box.clientHeight;
      if (pinned) bottom();
      else keepPlace(box);
      lookLeft();
      if (box.scrollHeight <= box.clientHeight + 80) void earlier();
    });
    observer.observe(list);
    observer.observe(box);
    return { destroy: () => observer.disconnect() };
  }
  function day(date: Date) {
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

<svelte:window onpointerdown={e => {
  if (tapped != null && (!(e.target instanceof Element) || !e.target.closest('article[data-id="' + tapped + '"]'))) tapped = undefined;
}}/>
<section aria-label={active.name} bind:this={pane}>
  {#if phone}
  <div class="heading" bind:clientWidth={headingWidth}>
    {#if narrow}<button class="icon back" aria-label={t('Back')} onclick={back}><Back size={26} strokeWidth={2.2}/></button>{/if}
    <button class="who" onclick={details}>
      <Avatar name={active.name} kind={active.chat.kind} file={active.picture} look={peerLook ?? null} load={picture} size={36} crew={active.crew} faces={active.faces}/>
      <span>
        <strong><span class="crop" use:named={peerLook}>{page.group?.name ?? active.name}</span>{#if official}<span class="official" aria-hidden="true"><Official size={16}/></span>{:else if active.peer}<Sign look={peerLook} size={16}/>{/if}</strong>
        <small>{room ? t('Public') + (count ? ' · ' + count + ' here' : '') : group
          ? (page.group?.count ?? active.count) + ' ' + t('Members').toLocaleLowerCase(settings.language)
          : active.listing || (official ? t('Official') + ' · Orien Network' : t('Direct message'))}</small>
      </span>
    </button>
    <button class="icon" aria-label={t('More')} title={t('More')} aria-expanded={sheet} onclick={() => sheet = true}><More size={22}/></button>
  </div>
  {#if sheet}
    <Modal title={page.group?.name ?? active.name} close={() => sheet = false}>
      <div class="sheet">
        <button class="action" onclick={() => fromSheet(find)}><Search size={18}/>{t('Search messages')}</button>
        {#if translate}
          <button class="action" aria-pressed={!!translating} onclick={() => fromSheet(translate)}><Languages size={18}/>{t('Translate messages')}<em>{translating ? 'On' : 'Off'}</em></button>
        {/if}
        {#if room}
          <button class="action" onclick={() => fromSheet(details)}><Users size={18}/>{t('Here now')}{#if count}<em>{count}</em>{/if}</button>
          <button class="action" onclick={() => fromSheet(mute)}>{#if muted}<Bell size={18}/>{:else}<BellOff size={18}/>{/if}{t(muted ? 'Unmute the group chat' : 'Mute the group chat')}</button>
          {#if page.you?.moderator}<button class="action" onclick={() => fromSheet(() => open({ kind: 'bans' }))}><Ban size={18}/>{t('Banned')}</button>{/if}
        {:else if group}
          <button class="action" onclick={() => fromSheet(details)}><Users size={18}/>{t('Group members')}</button>
        {:else if active.chat.kind === 'direct'}
          {#if active.peer}<button class="action" onclick={() => fromSheet(details)}><UserIcon size={18}/>@{active.name}</button>{/if}
          <button class="action" onclick={() => fromSheet(() => open({ kind: 'details' }))}><Settings size={18}/>Block, report or delete</button>
        {/if}
      </div>
    </Modal>
  {/if}
  {:else}
    <div class="heading" bind:clientWidth={headingWidth}>
      {#if narrow}<button class="icon" aria-label={t('Back')} onclick={back}><Back size={17}/></button>{/if}
      <button class="who" onclick={details}>
        <Avatar name={active.name} kind={active.chat.kind} file={active.picture} look={peerLook ?? null} load={picture} crew={active.crew} faces={active.faces}/>
        <span>
          <strong><span class="crop" use:named={peerLook}>{page.group?.name ?? active.name}</span>{#if official}<span class="official" aria-hidden="true"><Official size={15}/></span>{:else if active.peer}<Sign look={peerLook} size={15}/>{/if}</strong>
          <small>{room ? t('Public') + ' · ' + (count && !showCount ? count + ' here' : 'Orien Network') : group
            ? (page.group?.count ?? active.count) + ' ' + t('Members').toLocaleLowerCase(settings.language)
            : active.listing || (official ? t('Official') + ' · Orien Network' : t('Direct message'))}</small>
        </span>
      </button>
      {#if room}
        {#if faces.length}
          {#if showCount}
            <button class="here-count" onclick={details}>{count} here</button>
          {/if}
          <div class="here-faces">
            {#each faces as person (person.id)}
              <button title={person.name} aria-label={person.name} data-mp-name={person.bot || person.pet ? undefined : person.name} data-mp-id={person.id} onclick={() => open({ kind: 'profile', person })}>
                <Avatar name={person.name} id={person.id} file={person.picture} look={person.look} load={picture} size={26} pet={person.pet}/>
              </button>
            {/each}
            {#if count > faces.length}
              <button class="more" aria-label={count + ' here'} onclick={details}>+{count - faces.length}</button>
            {/if}
          </div>
        {/if}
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
  {/if}
  {#if shout}
    {@const message = shout.message}
    {@const own = mine(message)}
    {@const person = own ? message.author ?? page.you ?? you : message.author}
    {@const look = lookOf(message)}
    {@const words = shoutWords(message)}
    {@const thumb = message.kind === 'deleted' ? undefined : message.gif?.preview ?? message.pictures?.[0]?.name}
    <!-- Pinned on top while it lasts. The shouter's name takes the keyboard to the message;
         a click anywhere else on the bar does too, unless it selects words to copy. -->
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="shout" class:reach={frameOf(look)?.reach} style:--shout-done={1 - Math.min(1, shoutLeft / shoutLength)}
      onclick={event => { if (!(event.target instanceof Element && event.target.closest('button')) && !window.getSelection()?.toString()) showShout(); }}>
      <div class="shouter">
        <button class="who-shouted" data-mp-name={person && !person.bot && !person.pet ? person.name : undefined} data-mp-id={person?.id}
          title={person?.name ?? author(message)} onclick={showShout}>
          <Avatar name={person?.name ?? author(message)} kind={person?.bot ? 'room' : 'direct'} file={person?.picture} {look} size={30} load={picture} pet={person?.pet}/>
          <b><span use:named={look}>{person?.name ?? author(message)}</span><Sign {look}/></b>
        </button>
        <span class="shout-mark"><Megaphone size={14} strokeWidth={2.2}/>{t('Shout')}</span>
        <span class="shout-left" role="timer">{shoutClock(shoutLeft)}</span>
        {#if isFounder(page.you) || own}
          <button class="icon shout-end" title={t('End shout')} aria-label={t('End shout')}
            onclick={() => { confirmIssue = ''; confirm = { kind: 'end', shout }; }}><X size={15}/></button>
        {/if}
      </div>
      {#if words || thumb}
        <div class="shout-body">
          {#if words}<p class="selectable" dir="auto">{words}</p>{/if}
          {#if thumb}<span class="shout-thumb"><Picture file={thumb} load={picture} label={message.gif ? 'GIF' : t('Photos')}/></span>{/if}
        </div>
      {/if}
    </div>
  {/if}
  {#if room && available[0]}
    <button class="notice" onclick={() => { const next = available[0]!; available = available.slice(1); open({ kind: 'envelope', id: next.id }); }}>
      <span class="packet" aria-hidden="true"></span>
      {available.length === 1 ? t('A red envelope to open') : format('{0} red envelopes to open', available.length)} · <UserLabel person={available[0].sender} load={picture} size={22}/>
    </button>
  {:else if page.conversation?.listing}
    <div class="notice">
      <button onclick={() => open({ kind: 'details' })}>{page.conversation.buying ? 'Seller' : 'Buyer'} · {active.listing}</button>
    </div>
  {/if}
  {#if finding}
    <div class="find">
      <Search size={14}/>
      <input bind:this={searchInput} bind:value={term} aria-label={t('Search messages')} placeholder={t('Search messages')} maxlength="100" autocomplete="off" spellcheck="false"
        onkeydown={event => foundList?.key(event)}/>
      {#if query}<span role="status">{foundCount}</span>{/if}
      <button class="icon" aria-label={t('Close')} onclick={closeSearch}><X size={14}/></button>
    </div>
  {/if}
  {#if above && !found && !query}
    <div class="left-off"><div>
      <button class="go" disabled={jumping} aria-busy={jumping} onclick={jumpLeft}><Up size={15}/>{t('Jump to where you left off')}</button>
      <button class="shut" title={t('Close')} aria-label={t('Close')} onclick={dismiss}><X size={14}/></button>
    </div></div>
  {/if}
  <div class="view">
  {#if query}
    <Found bind:this={foundList} bind:count={foundCount} {term} chat={active.chat} {viewer} {page} {client} {picture} {translated} {spoken} lang={translating ? settings.language : undefined} going={reaching} go={id => void jump(id)}
      author={message => mine(message) ? page.you?.name ?? you?.name ?? t('You') : message.author?.name ?? active.name}
      writer={message => ({ ...(message.author ?? (mine(message) ? page.you ?? you : peer)), name: author(message) })}/>
  {/if}
  <div class="transcript" inert={query} bind:this={log} use:follow role="log" aria-label={active.name} aria-busy={loadingOlder}
    onpointerup={tap} onscroll={scrolled} onwheel={event => { if (event.deltaY < 0 && event.currentTarget.scrollTop <= 0) void earlier(); }}>
    <div class="history">
      {#if olderFailed && !start}
        <button class="action retry" onclick={() => earlier(true)}>{t('Try again')}</button>
      {/if}
      {#each entries as entry (entry.id)}
        {#if entry.newDay}<div class="day">{day(new Date(entry.at * 1000))}</div>{/if}
        {#if entry.here}<div class="day here" bind:this={line}>{t('You left off here')}</div>{/if}
        {#if entry.run}
          <Wins run={entry.run} {picture} {open} skin={wheelSkin}/>
        {:else if entry.message}
        <!-- A post sent as a link reads like one the group chat shares, once it's looked up. -->
        {@const linked = linkedIn(entry.message)}
        {@const message = linked ? { ...entry.message, post: posts?.(linked.post) ?? { id: linked.post, loading: true } } : entry.message}
        {@const prior = entry.prior}
        {@const own = mine(message)}
        {@const sticker = message.kind !== 'deleted' && !!message.sticker && isMood(message.sticker.mood)}
        {@const big = !message.reply_to && (!message.kind || message.kind === 'text') && !message.envelope && !message.wheel && !message.wheel_rays && !message.rays && !message.post && !message.pictures?.length && !message.gif && !sticker ? emojiCount(message.body) : 0}
        {@const same = !entry.newDay && prior && prior.kind !== 'system' && author(prior) === author(message) && message.created - prior.created < 180}
        {@const hasByline = room || group}
        {@const person = own ? message.author ?? page.you ?? you : message.author ?? peer}
        {@const modTag = moderatorTag(person)}
        {@const invite = message.kind !== 'deleted' && crewCards && !!crewInviteIn(message.body)}
        {@const plain = community && (!message.kind || message.kind === 'text') && !message.envelope && !message.post && !message.gif && !message.pictures?.length && !sticker}
        {@const piece = plain ? sharedPiece(message.body) : undefined}
        {@const tube = plain ? sharedVideo(message.body) : undefined}
        {@const offer = plain ? sharedOffer(message.body) : undefined}
        {@const mini = plain ? sharedApp(message.body) : undefined}
        {@const media = message.kind !== 'deleted' && (!!piece || !!tube || !!offer || !!mini || !!message.pictures?.length || !!message.gif || invite || !!message.post)}
        {@const privateMedia = media && !piece && !tube && !offer && !mini && !room && !group && !invite && !message.post}
        {@const out = message.id < 0 ? going.get(message.id) : undefined}
        {@const showTools = !out && viewer && (allowed || (room && !own)) && !['deleted', 'paid', 'request'].includes(message.kind ?? '')}
        {@const bare = big > 0 || sticker || (!!message.envelope && message.kind !== 'deleted')}
        {@const skin = !bare && !media && message.kind !== 'deleted' ? bubbleOf(lookOf(message)) : undefined}
        {@const captionSkin = media && message.kind !== 'deleted' ? bubbleOf(lookOf(message)) : undefined}
        {@const reactions = chips(message)}
        {@const sentWith = effectOf(message)}
        {#if message.kind === 'system'}
          <p class="system" data-id={message.id}>{messageText(message, t)}</p>
        {:else}
          <article use:rests class="look-beat" style:--look-beat={beatOf(message.id)} data-id={message.id} class:own class:same class:tapped={tapped === message.id} class:direct={!!showTools && !room && !group} class:named={mentionsOf(message, members)?.some(person => person.id === viewer)}
            class:shouted={shout?.message.id === message.id} class:outgoing={!!out} class:unsent={!!out?.failed}>
            <!-- Every chat, direct ones too, shows both sides' faces the same way, once per run of
                 messages, so whatever is drawn on people (pictures, frames) shows on you as well. -->
            <div class="face">{#if !same && person}
              <button disabled={person.bot} aria-label={person.name} data-mp-name={person.bot || person.pet ? undefined : person.name} data-mp-id={person.id} onclick={() => open({ kind: 'profile', person })}>
                <Avatar name={person.name} kind={person.bot ? 'room' : 'direct'} file={person.picture} look={lookOf(message)} size={28} load={picture} pet={person.pet}/>
              </button>
            {/if}</div>
            {#snippet tools()}
              {#if showTools}
                {@const shoutable = room && own && allowed && message.kind !== 'deleted' && !message.envelope && !message.wheel && !message.rays && !message.crew && !message.post
                  && shout?.message.id !== message.id}
                <MessageTools {message} {own} {room} {group} {allowed} {quick}
                  shout={shoutable ? () => { tapped = undefined; confirmIssue = ''; confirm = { kind: 'shout', message }; } : undefined}
                  shoutLabel={t('Shout') + ' · ' + shoutPrice(shoutCost, t, format)}
                  moderator={!!page.you?.moderator} protectedShout={shout?.message.id === message.id && !isFounder(page.you)}
                  admin={!!page.group?.admin} sending={!!draft.sending} busy={updating}
                  reply={() => reply(message)} edit={() => { tapped = undefined; void composer?.edit(message); }}
                  react={(emoji, boost) => react(message, emoji, boost)}
                  remove={() => change({ kind: 'remove', chat: active.chat, id: message.id })}
                  report={() => { tapped = undefined; open({ kind: 'report', id: message.id }); }}
                  ban={(id, on) => change({ kind: 'ban', id, on })}/>
              {/if}
            {/snippet}
            <div class="content" class:media class:sticker class:privateMedia class:privateGif={privateMedia && !!message.gif} class:chart={media && isChart(message.pictures)}>
              {#if hasByline && !same}
                <div class="byline">
                  <b><span use:named={lookOf(message)}>{own ? person?.name ?? author(message) : author(message)}</span><Sign look={lookOf(message)}/>{modTag ? ' · ' + t(modTag) : person?.banned ? ' · ' + t('Banned') : person?.bot ? ' · Bot' : person?.pet ? ' · Orien' : ''}</b>
                  {#if shout?.message.id === message.id}<span class="shout-mark" title={t('Shout')}><Megaphone size={12} strokeWidth={2.2}/>{t('Shout')}</span>{/if}
                  {@render timestamp(message)}
                  {@render tools()}
                </div>
              {/if}
              <div class="message-line">
                <div class="bubble {skin?.class ?? ''}" style={skin?.style} class:skin={!!skin} class:removed={message.kind === 'deleted'} class:bare>
                  {#if skin?.rain}<Rain cell={10} under/>{/if}
                  {#snippet replyQuote()}
                    {@const quote = message.reply_to!}
                    <button class="quote" onclick={() => jump(quote.id)}>
                      {#if quote.author_name}<strong><UserLabel person={authors.get(quote.author_name) ?? { name: quote.author_name }} load={picture}/></strong>{/if}
                      <span dir="auto">{quoteText(quote)}</span>
                    </button>
                  {/snippet}
                  <Content {piece} {tube} {offer} {mini} {linked} chat={targetOf(message.id)} {message} {members} {viewer} skin={captionSkin} {picture} {open} youtube={client.youtube} quote={message.reply_to ? replyQuote : undefined}
                    translation={translated(message.id)} bind:original={originals[message.id]}
                    spoken={message.post && spoken?.(message.post.id)} {translating}/>
                  {#if !hasByline}
                    {@render timestamp(message)}
                  {:else if same && message.edited}
                    <span class="edited">{t('Edited')}</span>
                  {/if}
                </div>
                {#if !hasByline || same}{@render tools()}{/if}
              </div>
              {#if out?.failed}
                <!-- On its way it looks sent, with nothing under it. Only one that didn't go says so. -->
                <div class="going" role="alert">
                  <span title={tr(out.failed)}>{t('Not sent')}</span>
                  <button onclick={() => retry?.(message.id)}>{t('Try again')}</button>
                  <button onclick={() => discard?.(message.id)}>{t('Remove')}</button>
                </div>
              {/if}
              {#if sentWith}
                <button class="sent-with" onclick={() => play(message)}><Sparkles size={11}/>{format('Sent with {0}', lookName(sentWith.label))}</button>
              {/if}
              {#if reactions.length || message.earned}
                <div class="reactions">
                  {#each reactions as reaction (reaction.emoji)}
                    {@const supers = superTitle(reaction, format, t)}
                    <!-- A super reaction's chip has a prismatic edge and bursts when one is new.
                         Yours stays: tapping it plays its burst again instead of taking it back. -->
                    <button class:mine={reaction.me || reaction.mine} class:super-chip={!!reaction.super} title={supers}
                      aria-label={[reaction.names?.length ? reaction.emoji + ' · ' + reaction.names.join(', ') : reaction.emoji, supers].filter(Boolean).join(' · ')}
                      data-zoom-emoji={reaction.emoji} data-zoom-who={reaction.names?.join(', ') ?? ''}
                      aria-pressed={!!(reaction.me || reaction.mine)} disabled={!allowed || (updating && !reaction.super_me)}
                      use:superChip={{ place, id: message.id, emoji: reaction.emoji, super: reaction.super, super_at: reaction.super_at }}
                      onclick={event => reaction.super_me ? superBurst(event.currentTarget) : toggle(message, reaction.emoji)}>
                      {#if reaction.super}<span class="super-mark" aria-hidden="true"></span>{/if}{reaction.emoji} {reaction.count}</button>
                  {/each}
                  {#if message.earned}<small><Ray size={14}/>+{message.earned} {message.earned === 1 ? 'Ray' : 'Rays'}</small>{/if}
                </div>
              {/if}
            </div>
          </article>
        {/if}
        {/if}
      {:else}
        <div class="empty">{t('Nothing here yet.')}</div>
      {/each}
    </div>
  </div>
  </div>
  <footer bind:this={foot}>
    {#if !pinned && !query}<button class="action down" title={t('Jump to newest')} aria-label={t('Jump to newest')} onclick={bottom}><Down size={15}/></button>{/if}
    {#if issue}<p role="alert">{tr(issue)} <button class="action" onclick={() => issue = ''}>{t('Close')}</button></p>{/if}
    {#if thinking}<small class="typing">OrienBot is thinking…</small>
    {:else if typing && allowed}<small class="typing">{typing} {typing.includes(', ') ? 'are' : 'is'} typing…</small>{/if}
    {#if allowed && viewer}
      <Composer bind:this={composer} {active} bind:draft {viewer} {client} {picture} {act} {open} {members} {effects} due={due && room}
        shoutCost={room ? shoutCost : undefined} live={shout ? { id: shout.id, left: shoutLeft } : undefined}
        replyText={draft.reply && quoteText(draft.reply)}
        replyAuthor={draft.reply && authors.get(draft.reply.author)}
        send={() => { if (!draft.edit) { closeSearch(); bottom(); } send(); }}/>
    {:else if !viewer || (room && !page.you?.banned)}
      <p>{!viewer ? 'Sign in to Orien Network to write here.' : t('Link one of your wallets to chat, reply or react.')}
        <button class="action" onclick={manageWallets}>{t(viewer ? 'Link a wallet' : 'Sign in')}</button>
        {#if !viewer}
          <button class="action" onclick={() => reload()}>{t('Try again')}</button>
        {/if}
      </p>
    {:else if room}<p>{t('Banned from the group chat')}</p>
    {:else}<p>{t('Blocked')} <button class="action" onclick={() => open({ kind: 'details' })}>{t('Unblock')}</button></p>{/if}
  </footer>
</section>

{#if confirm}
  {@const message = confirm.kind === 'end' ? confirm.shout.message : confirm.message}
  {@const words = shoutWords(message)}
  <Modal size="sm" title={confirm.kind === 'end' ? t('End this shout?') : t('Shout this message?')}
    subtitle={confirm.kind === 'shout' ? format('It glows on top of the group chat for {0} minutes.', shoutMinutes) : undefined}
    busy={confirming} close={closeConfirm}>
    {#if words}<p class="confirm-words selectable" dir="auto">{words}</p>{/if}
    {#if confirmIssue}<p class="confirm-issue" role="alert">{tr(confirmIssue)}</p>{/if}
    {#snippet footer()}
      {#if confirm?.kind === 'end'}
        {@const live = confirm.shout}
        <button class="action primary" disabled={confirming} onclick={() => endShout(live)}>{t('End shout')}</button>
      {:else if confirm}
        {@const chosen = confirm.message}
        <button class="action primary" disabled={confirming} onclick={() => shoutMessage(chosen)}>{t('Shout') + ' · ' + shoutPrice(shoutCost, t, format)}</button>
      {/if}
      <button class="action" disabled={confirming} onclick={closeConfirm}>{t('Cancel')}</button>
    {/snippet}
  </Modal>
{/if}

<style>
  section { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  .heading, .find, .who, .notice, .reactions, article, .day { display: flex; gap: 10px; align-items: center; }
  .heading { padding: 4px 22px; min-height: 65px; border-bottom: 1px solid var(--stroke); }
  .who { flex: 1; min-width: 0; text-align: left; }
  .who > span { min-width: 0; }
  .here-count, .here-faces { display: flex; align-items: center; flex: none; }
  .here-count { gap: 6px; color: var(--dim); font-size: calc(12px * var(--chat-text, 1)); }
  .here-count::before { content: ''; width: 7px; height: 7px; background: #4fc27f; border-radius: 50%; }
  .here-count:hover { color: var(--ink); }
  .here-faces button { position: relative; border-radius: 50%; border: 2px solid var(--background); background: var(--surface); }
  /* A grid, so the button is exactly the avatar plus its border: the dark circle stays round and
     centred on a frame's ring, not stretched below it by the line height. */
  .here-faces button:not(.more) { display: grid; place-items: center; line-height: 0; isolation: isolate; clip-path: inset(-1px round 50%); }
  /* A Rays shop frame's art (horns, hats, wings) stands out past the circle: let it show. */
  .here-faces button:not(.more):has(> :global(.look-frame)) { clip-path: none; }
  .here-faces button + button { margin-left: -8px; }
  .here-faces button:is(:hover, :focus-visible) { z-index: 1; transform: translateY(-2px); }
  .here-faces .more { height: 30px; min-width: 30px; padding: 0 5px; border-radius: 15px; font-size: calc(11px * var(--chat-text, 1)); }
  .packet { width: 20px; height: 14px; border-radius: 3px; background: radial-gradient(circle, #ffdb87 2.5px, transparent 3px), linear-gradient(154deg, #eb4635 49%, #b50f21 50%); }
  .notice { font-size: calc(12px * var(--chat-text, 1)); padding: 9px 18px; justify-content: center; background: var(--panel); color: var(--quiet); }
  .typing { display: block; margin: 0 0 7px; }
  .who strong, .who small, .quote span { display: block; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .who strong { font-size: calc(14px * var(--chat-text, 1)); letter-spacing: -.018em; font-weight: 550; }
  /* The name truncates; a star sign stays beside it. */
  .who strong { display: flex; align-items: center; }
  .official { display: grid; flex: none; margin-inline-start: 4px; color: var(--accent); }
  .who .crop { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  small { font-size: calc(11.5px * var(--chat-text, 1)); color: var(--dim); }
  .find { font-size: calc(12px * var(--chat-text, 1)); color: var(--dim); min-height: 41px; padding: 0 22px; border-bottom: 1px solid var(--stroke); }
  input, input:focus-visible { flex: 1; color: var(--ink); outline: none; min-width: 0; }
  .view { position: relative; display: flex; flex-direction: column; flex: 1; min-height: 0; }
  .transcript { flex: 1; min-height: 0; overflow: auto; overflow-anchor: none; padding: 0 clamp(18px, 2.2vw, 46px) 8px; }
  .history { display: flow-root; }
  .retry { display: block; margin: 14px auto; }
  .day, .system { justify-content: center; font-size: calc(11.5px * var(--chat-text, 1)); color: var(--dim); text-align: center; margin: 20px 0 12px; }
  .day::before, .day::after { content: ''; height: 1px; background: var(--divider); flex: 1; }
  .day.here { color: var(--ink); font-weight: 550; }
  .day.here::before, .day.here::after { background: var(--quiet); opacity: .5; }
  /* Over the messages, taking no room of its own, so nothing moves when it comes or goes. */
  .left-off { position: relative; z-index: 3; height: 0; flex: none; }
  .left-off > div { position: absolute; top: 12px; left: 50%; transform: translateX(-50%); display: flex; width: max-content; max-width: calc(100% - 24px);
    background: var(--panel); border: 1px solid var(--stroke); border-radius: 20px; box-shadow: 0 4px 15px #0003; font-size: calc(12.5px * var(--chat-text, 1)); color: var(--ink); }
  .left-off button { display: flex; align-items: center; min-height: 36px; color: inherit; }
  .left-off .go { gap: 8px; padding: 6px 4px 6px 14px; font-weight: 550; text-align: left; }
  .left-off .shut { padding: 0 12px 0 8px; color: var(--dim); }
  .left-off :global(svg) { flex: none; }
  .left-off button:hover { opacity: .75; }
  :global(.phone) .left-off button { min-height: 44px; }
  article { position: relative; margin-top: 15px; gap: 9px; align-items: end; }
  article.same { margin-top: 4px; }
  .face { align-self: start; width: 28px; padding-top: 2px; flex: none; }
  /* OrienBot's face can't be opened, but stays at full strength, like everyone's. */
  .face button:disabled { opacity: 1; cursor: default; }
  .content { max-width: min(76%, 740px); min-width: 0; }
  .byline { display: flex; align-items: center; flex-wrap: wrap; gap: 2px 8px; margin: 0 0 5px 3px; font-size: calc(12px * var(--chat-text, 1)); }
  .byline b { color: var(--quiet); font-weight: 550; }
  .direct .message-line { position: relative; }
  /* Room beside the bubble for its tools, after the face. */
  .direct .content { max-width: min(76%, 740px, calc(100% - 115px)); }
  .direct.own .content { max-width: min(76%, 740px, calc(100% - 179px)); }
  .content:not(.media) .byline + .message-line .bubble { width: fit-content; max-width: 100%; }
  .own .byline { flex-direction: row-reverse; margin: 0 3px 5px 0; }
  .own .content:not(.media) .byline + .message-line .bubble { margin-left: auto; }
  .bubble { background: var(--surface); border-radius: 5px 15px 15px; padding: 10px 13px;
    font-size: calc(13.5px * var(--chat-text, 1)); line-height: 1.5; color: var(--ink); letter-spacing: -.006em; }
  .own { flex-direction: row-reverse; }
  /* Mirror everyone else's corner: the square one points at your face, top right. */
  .own .bubble { border-radius: 15px 5px 15px 15px; background: var(--selected); position: relative; isolation: isolate; }
  .own .bubble::before { content: ''; background: var(--accent); opacity: .14; border-radius: inherit; position: absolute; inset: 0; z-index: -1; }
  .bubble.bare, .own .bubble.bare { background: none; padding: 0 2px; }
  .own .bubble.bare::before { display: none; }
  .bubble.bare time { display: block; margin: 2px 0 0; }
  .own .bubble.bare { text-align: right; }
  .content.media { width: 420px; max-width: 100%; }
  /* Photos and GIFs are narrower in direct chats. A crew invite card isn't: it's as wide as in the group chat. */
  .content.privateMedia { width: min(300px, 74%); }
  .content.privateGif { width: min(240px, 70%); }
  /* A shared price chart is larger than a photo, so its prices and times can be read. */
  .content.media.chart { width: 480px; }
  .direct .content.media.chart { max-width: calc(100% - 115px); }
  .direct.own .content.media.chart { max-width: calc(100% - 179px); }
  .media .bubble { width: 100%; padding: 0; background: none; }
  .media .bubble::before { display: none; }
  .media .bubble time { display: block; margin: 2px 0 0; font-size: calc(11px * var(--chat-text, 1)); color: var(--dim); }
  .own .media time { text-align: right; }
  /* A tall picture narrows to its own shape; yours stays against your side. */
  .own .media .bubble :global(.media), .own .media .bubble :global(.invite), .own .media .bubble :global(:is(.post, .made)) { margin-left: auto; }
  :is(.media, .sticker) .bubble :global(.caption) { width: fit-content; max-width: 100%; background: var(--surface); border-radius: 5px 15px 15px; padding: 10px 13px; }
  .own :is(.media, .sticker) .bubble :global(.caption) { margin-left: auto; border-radius: 15px 5px 15px 15px; background: var(--selected); position: relative; isolation: isolate; text-align: left; }
  .own :is(.media, .sticker) .bubble :global(.caption)::before { content: ''; background: var(--accent); opacity: .14; border-radius: inherit; position: absolute; inset: 0; z-index: -1; }
  /* An Orien sticker stands on its own with no bubble behind it, as a GIF does;
     a reply quote keeps a small bubble of its own above it. */
  .sticker .bubble { padding: 0; }
  .sticker .bubble :global(.caption) { margin-bottom: 2px; }
  .sticker .quote { margin: 0; }
  .named .bubble { outline: 1px solid var(--accent); }
  /* A bubble skin from the Rays shop, on both sides of the chat. */
  .bubble.skin, .own .bubble.skin { background: var(--skin); box-shadow: var(--skin-edge, none); }
  /* A caption under a photo, GIF or shared post wears the sender's skin too. */
  :is(.media, .sticker) .bubble :global(.caption.skin), .own :is(.media, .sticker) .bubble :global(.caption.skin) { background: var(--skin); box-shadow: var(--skin-edge, none); position: relative; overflow: hidden; isolation: isolate; }
  .own :is(.media, .sticker) .bubble :global(.caption.skin)::before { display: none; }
  .own .bubble.skin::before { display: none; }
  .removed { color: var(--dim); font-style: italic; }
  .bubble strong { display: block; margin-top: 3px; font-weight: 570; }
  /* Not pre-wrap: it showed the gap between the name and the text as an empty line. */
  .quote { white-space: normal; user-select: text; -webkit-user-select: text; }
  .quote { display: block; text-align: left; max-width: 100%; border-left: 2px solid var(--accent); padding: 1px 0 1px 9px; color: var(--quiet); font-size: calc(12px * var(--chat-text, 1)); margin: 0 0 6px; }
  time, .edited { display: inline-block; font-size: calc(10.5px * var(--chat-text, 1)); color: var(--dim); white-space: nowrap; }
  .bubble time, .edited { margin-left: 9px; }
  .own time { color: var(--quiet); }
  @media (hover: none) {
    .direct .content, .direct.own .content { max-width: 84%; }
  }
  /* What a message was sent with: quiet, under its bubble, and a click plays it again. */
  .sent-with { display: flex; align-items: center; gap: 4px; width: fit-content; margin: 4px 3px 0; font-size: calc(10.5px * var(--chat-text, 1)); color: var(--dim); }
  .sent-with:hover { color: var(--ink); }
  .own .sent-with { margin-left: auto; }
  /* A message on its way looks sent at once, in place; only one that didn't go is faded. */
  .unsent .message-line { opacity: .5; }
  .going { display: flex; align-items: center; gap: 8px; width: fit-content; margin: 4px 3px 0; font-size: calc(10.5px * var(--chat-text, 1)); color: var(--dim); }
  .own .going { margin-left: auto; }
  .unsent .going span { color: var(--danger, #ff6b6b); }
  .going button { padding: 0; border: 0; background: none; font: inherit; color: var(--ink); text-decoration: underline; text-underline-offset: 2px; cursor: pointer; }
  .reactions { margin-top: 4px; gap: 4px; flex-wrap: wrap; }
  .reactions small { display: inline-flex; align-items: center; gap: 3px; }
  .own .reactions { justify-content: end; }
  .reactions button { font-size: calc(11px * var(--chat-text, 1)); background: var(--surface); border: 1px solid var(--stroke); border-radius: 12px; color: var(--quiet); padding: 2px 7px; }
  footer { --gutter: 20px; --composer-gutter: 20px; --composer-top: 14px; padding: 14px var(--gutter) 18px; position: relative; }
  footer p { color: var(--dim); font-size: calc(12.5px * var(--chat-text, 1)); margin: 0 0 9px; text-align: center; }
  .down { position: absolute; right: 23px; bottom: calc(100% + 4px); background: var(--panel); padding: 0; border-radius: 50%; }
  @media (max-width: 800px) {
    .heading { padding: 4px 8px; gap: 4px; }
    footer { --gutter: 10px; --composer-gutter: 10px; --composer-top: 10px; padding: 10px; }
    .transcript { padding: 0 10px 8px; }
    .content { max-width: calc(100% - 92px); }
  }
  /* iPhone: a navigation bar (Back, face and title, More) and 16 pt side margins. */
  :global(.phone) .heading { padding: 0 6px 0 2px; gap: 2px; min-height: 56px; }
  :global(.phone) .heading .back { padding: 0; min-width: 40px; color: var(--ink); }
  :global(.phone) .who { gap: 10px; min-height: 44px; padding: 0 4px; }
  :global(.phone) .who strong { font-size: calc(1.0625rem * var(--chat-text, 1)); font-weight: 600; letter-spacing: -.02em; line-height: 1.25; }
  :global(.phone) .who small { font-size: calc(.8125rem * var(--chat-text, 1)); line-height: 1.3; }
  :global(.phone) .heading > .icon:last-child { color: var(--ink); }
  :global(.phone) .find { padding: 0 6px 0 16px; min-height: 48px; }
  :global(.phone) .transcript { padding: 0 16px 8px; }
  :global(.phone) footer { --gutter: 16px; --composer-gutter: 16px; --composer-top: 8px; padding: 8px 16px 10px; }
  :global(.phone) .down { right: 16px; width: 44px; height: 44px; }
  :global(.phone) .reactions { gap: 6px; }
  :global(.phone) .reactions button { min-height: 30px; padding: 0 10px; border-radius: 15px; }
  /* A reaction you've given: tinted and outlined, so it reads at a glance. */
  .reactions button.mine { background: color-mix(in oklab, var(--accent) 26%, transparent);
    border-color: var(--accent); color: var(--accent); font-weight: 600; }
  /* A super reaction: the prismatic edge (super.css) over the chip's own fill. */
  .reactions button.super-chip.mine { --super-fill: color-mix(in oklab, var(--accent) 26%, var(--surface)); }
  .reactions .super-mark { margin-right: 3px; vertical-align: -.1em; }
  .sheet { display: grid; margin: -8px -12px 0; }
  .sheet .action { justify-content: flex-start; gap: 14px; width: 100%; min-height: 52px; padding: 0 12px;
    border: none; border-radius: 0; background: none; color: var(--ink); font-size: calc(15px * var(--chat-text, 1)); font-weight: 500; text-align: left; }
  .sheet .action + .action { border-top: 1px solid var(--divider); }
  .sheet .action :global(svg) { flex: none; color: var(--quiet); }
  .sheet em { margin-left: auto; font-style: normal; color: var(--dim); }
  .sheet .action[aria-pressed=true] em { color: var(--accent); }

  /* A shout: pinned on top of the group chat while it lasts, in the warm gold
     of Rays, edge to edge under the header. Long words scroll inside it, so it
     never takes more than about a third of the chat. */
  .shout, article.shouted { --gold: #ffbd50; --gold-ink: #edc07a; }
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) :is(.shout, article.shouted) {
    --gold-ink: #864d06;
  }
  .shout { position: relative; flex: none; display: flex; flex-direction: column; gap: 4px; max-height: 33%; padding: 13px 22px 11px;
    border-bottom: 1px solid color-mix(in oklab, var(--gold) 30%, var(--stroke)); cursor: pointer;
    background: linear-gradient(100deg, color-mix(in oklab, var(--gold) 14%, transparent), color-mix(in oklab, var(--gold) 5%, transparent) 60%, transparent); }
  /* The time left: a gold hairline along the bottom edge that shortens to nothing. */
  /* Ears, hats and wings reach up to 44% above the 30px portrait (43% sideways):
     give them room so the art never touches the bar's top edge or the column's side. */
  .shout.reach { padding-top: calc(30px * .44 + 6px); }
  .shout::after { content: ''; position: absolute; left: 0; right: 0; bottom: -1px; height: 1px; background: var(--gold);
    transform-origin: left; transform: scaleX(calc(1 - var(--shout-done, 0))); transition: transform .5s linear; }
  .shouter { flex: none; display: flex; align-items: center; gap: 10px; min-width: 0; }
  .who-shouted { display: flex; align-items: center; gap: 9px; min-width: 0; text-align: left; }
  .who-shouted b { display: flex; align-items: center; min-width: 0; font-size: calc(13px * var(--chat-text, 1)); font-weight: 600; color: var(--ink); letter-spacing: -.01em; }
  .who-shouted b > span { overflow-wrap: anywhere; }
  .shout-mark { display: inline-flex; align-items: center; gap: 4px; flex: none; color: var(--gold-ink); font-size: calc(11.5px * var(--chat-text, 1)); font-weight: 650; }
  .shout-mark :global(svg) { filter: drop-shadow(0 0 var(--shout-glow, 4px) color-mix(in srgb, var(--gold) 75%, transparent));
    animation: shout-breathe 2.6s ease-in-out infinite alternate; }
  .shout-left { margin-left: auto; flex: none; font-size: calc(12px * var(--chat-text, 1)); font-weight: 600; font-variant-numeric: tabular-nums; color: var(--gold-ink); }
  .shout-end { flex: none; width: 26px; height: 26px; min-height: 26px; margin: -3px -6px -3px 0; }
  .shout-body { display: flex; align-items: flex-start; gap: 12px; min-height: 0; overflow-y: auto; overscroll-behavior: contain; padding-left: 39px; }
  .shout-body p { flex: 1; min-width: 0; font-size: calc(13.5px * var(--chat-text, 1)); line-height: 1.5; color: var(--ink); white-space: pre-wrap; overflow-wrap: anywhere; }
  .shout-thumb { position: sticky; top: 0; flex: none; width: 46px; height: 46px; border-radius: 8px; overflow: hidden; background: var(--surface);
    box-shadow: 0 0 0 1px color-mix(in oklab, var(--gold) 35%, transparent); }
  :global(.phone) .shout { padding: 13px 16px 11px; }
  :global(.phone) .shout.reach { padding-top: calc(30px * .44 + 6px); }
  @media (max-width: 800px) { .shout { padding-inline: 12px; } .shout.reach { padding-left: calc(30px * .43 + 4px); } }

  /* The shouted message glows in the chat too: one smooth breath in and out. */
  @property --shout-glow { syntax: '<length>'; inherits: true; initial-value: 0px; }
  .byline .shout-mark { font-size: calc(11px * var(--chat-text, 1)); gap: 3px; }
  .shouted .message-line { animation: shout-breathe 2.6s ease-in-out infinite alternate; }
  .shouted .bubble { filter: drop-shadow(0 0 var(--shout-glow, 6px) color-mix(in srgb, var(--gold) 72%, transparent)); }
  .shouted .content:not(.media) .bubble:not(.bare) { outline: 1px solid color-mix(in srgb, var(--gold) 80%, transparent); outline-offset: 1px; }
  @keyframes shout-breathe { from { --shout-glow: 3px; } to { --shout-glow: 11px; } }
  @media (prefers-reduced-motion: reduce) {
    .shouted .message-line, .shout-mark :global(svg) { animation: none; --shout-glow: 7px; }
  }
  .confirm-words { color: var(--quiet); font-size: calc(13.5px * var(--chat-text, 1)); line-height: 1.5; white-space: pre-wrap; overflow-wrap: anywhere;
    max-height: 30vh; overflow-y: auto; border-left: 2px solid #ffbd50; padding-left: 10px; }
  .confirm-issue { color: var(--danger, #ff7b72); font-size: calc(12.5px * var(--chat-text, 1)); }
</style>
