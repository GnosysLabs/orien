import { sharedVideo } from '../features/orientube/share.ts';
import { sharedPiece } from '../features/collectables/share.ts';
import { sharedOffer } from '../features/exchange/share.ts';
import { sharedApp } from '../features/apps/share.ts';
import { linkedPost } from '../features/community/postLink.ts';
import type { Meme } from '../features/memes/meme.ts';
import { crewNotice, crewWin } from '../features/crew/notices.ts';
import type { Look, Photo as PostPhoto, Post } from './community.ts';
import type { Label } from '../labels.ts';
import type { PetFace, PetMessage, PetSaid, PetState, PetSummary } from './pets.ts';
import type { Sticker, StickerMood } from '../features/pets/stickers.ts';
import type { Adventure, BattleResponse, Member } from '../features/battle/battle.ts';

export type Person = { id: number; name: string; picture?: string | null; banner?: string | null;
  admin?: boolean; banned?: boolean; moderator?: boolean; bot?: boolean; verified?: boolean; bio?: string; look?: Look | null;
  /** Someone's Orien (the pet), drawn from its seed instead of a picture. */
  pet?: PetFace | null };
/** Cyph3r's account number: Orien's founder. Names can change, this can't. */
const FOUNDER = 1;
export const isFounder = (person?: Person | null) => person?.id === FOUNDER && !!person.moderator;
/** The tag beside a moderator's name in the group chat. */
export const moderatorTag = (person?: Person | null): Label | undefined =>
  !person?.moderator ? undefined : isFounder(person) ? 'Founder' : 'Moderator';
/** Orien's own account. Its name is kept back from everyone else, and a private
 *  chat names the other side without saying it's the bot. */
export const isOrienBot = (name?: string | null) => name?.toLowerCase() === 'orienbot';
export type Chat =
  | { kind: 'room' }
  | { kind: 'pet' }
  /** Orien Announcements: one-way posts from Orien to everyone. */
  | { kind: 'announcements' }
  | { kind: 'direct' | 'group'; id: number }
  | { kind: 'person'; id: number; name: string };

export interface Gif { id: string; url: string; preview: string; width: number; height: number }
export interface Photo { name: string; width: number; height: number }
export interface Envelope {
  id: number; sender: Person; orn: string; shares: number; left: number; state: string; expires: number;
  mine?: string | null; yours: boolean; claims: (Person & { orn: string; luckiest: boolean })[];
  /** The skin it was sent in: its sender's `envelope` item then (skins.ts paints it), or none. */
  skin?: string | null;
}
/** One of today's spins. A Rays spin has `rays` (status "added"); only on the
 *  day the wheel switched to Rays can an earlier ORN spin (`orn`, paying/paid)
 *  be among them, and its slot is on the old ORN wheel. */
export interface WheelSpin { slot: number; rays?: number | null; orn?: string | null; wallet: string; status: string }
/** The lucky wheel as `me/wheel?unit=rays` answers: it pays Rays, added to the account at once.
 *  A Market from before the switch ignores `?unit=rays` and answers the old
 *  ORN shape: no `unit`, and prizes in `orn` (paid to a wallet). */
export interface Wheel {
  unit?: 'rays'; active?: boolean; signed_in?: boolean;
  prizes: { rays?: number; orn?: string; chance: number }[]; spins: WheelSpin[]; today?: WheelSpin | null;
  hours: number; hours_required?: number; wallet?: string | null;
  tiers: { hours: number; spins: number }[]; spins_earned?: number; spins_left: number; can_spin: boolean;
  reason?: string | null; next: number;
}
/** A win line in the group chat, ORN from the old wheel (chat history) or Rays.
 *  The last slot (5) is the jackpot; the oldest ORN lines name it only by turn. */
export type WheelWin = { unit: 'orn' | 'rays'; amount: number; jackpot: boolean };
export function wheelWin(message: Message): WheelWin | undefined {
  const rays = message.wheel_rays, orn = message.wheel;
  if (rays) return { unit: 'rays', amount: Number(rays.rays) || 0, jackpot: (rays.slot ?? rays.turn) === 5 };
  if (orn) return { unit: 'orn', amount: Number(orn.orn) || 0, jackpot: (orn.slot ?? orn.turn) === 5 };
}
/** The newest message that is news: a lucky wheel win isn't, so it never puts a
 *  dot on Messages and the group chat's row shows what was last said. */
export function newestTalk(messages: Message[]): Message | undefined {
  for (let i = messages.length - 1; i >= 0; i--) if (!wheelWin(messages[i]!)) return messages[i];
}
export interface SharedPost {
  id: number; body?: string; author?: Person | null; gone?: boolean; kind?: string;
  /** Shared by a link that hasn't been looked up yet. */ loading?: boolean;
  replies?: number; reposts?: number; pictures?: PostPhoto[]; gif?: Gif;
  /** A meme from the meme maker, drawn in place of `body`: its captions. */
  meme?: Meme | null;
  /** What one of the network's own posts reports: it has no words in `body`. */
  data?: Post['data']; subject?: Post['subject']; created?: number;
}
/** A reaction chip. Only with super reactions: how many people super
 *  reacted with it, when the newest was (unix seconds), and whether you did. */
export type Reaction = {
  emoji: string; count: number; me?: boolean; mine?: boolean; names?: string[];
  super?: number; super_at?: number; super_me?: boolean;
};
export interface Message {
  id: number;
  created: number;
  body: string;
  kind?: string;
  edited?: number;
  sender?: number;
  author?: Person | null;
  mine?: boolean;
  amount?: string | number | null;
  reply_to?: { id: number; author_name: string; body: string; kind?: string } | null;
  reactions?: Reaction[];
  pictures?: Photo[];
  gif?: Gif | null;
  envelope?: Envelope | null;
  link?: { url: string; title?: string; description?: string; site?: string; image?: Photo };
  mentions?: Person[];
  /** An ORN win on the old lucky wheel (chat history). */
  wheel?: { orn: string; turn: number; slot?: number } | null;
  /** A Rays win on the lucky wheel. */
  wheel_rays?: { rays: number; slot: number; turn: number } | null;
  rays?: { people: number; orn: string; rays?: number; top?: Person[] } | null;
  earned?: number;
  /** A crew's weekly goal met, as OrienBot posts it in the group chat. */
  crew?: { name: string; slug: string | null; emblem: string; level: number; colour: string | null; goal: string | null; rays: number | null; miners: string[] } | null;
  post?: SharedPost;
  post_only?: boolean;
  /** From a search: its words, and its shared post's, in the language searched in. */
  translated?: string;
  post_translated?: string;
  /** The send effect its sender picked from the Rays shop ("send-confetti"), played as it lands. */
  effect?: string | null;
  /** An Orien sticker (pets/stickers.ts), drawn in place of `body`: its words are for apps that can't. */
  sticker?: Sticker | null;
}
/** A shout: someone paid Rays for their group chat message to glow, pinned on
 *  top of the group chat, for a few minutes. One at a time across the network. */
export interface Shout {
  id: number; message: Message; started: number; ends: number;
  /** Seconds left by the Market's clock when it answered. Count down from it, never against the local clock. */
  left: number;
}
/** Whether you can shout now, and what it costs. */
export interface ShoutInfo {
  shout: Shout | null;
  /** Rays a shout costs. The native side sends prices as exact strings. */
  price: number | string; minutes: number;
  /** Shouts cost these accounts nothing. */
  free: boolean;
  /** Settled Rays. */
  balance: number;
  can: boolean;
  why: null | 'signin' | 'talk' | 'rays' | 'busy' | 'short';
  /** The Market's own English. */
  reason: string | null;
  /** Seconds until the live shout ends (why = busy). */
  wait: number;
  /** Rays short (why = short). */
  need: number;
}

interface Summary { id: number; updated: number; unread: boolean; last: Message | null }
export interface Conversation extends Summary {
  with: number; with_name: string; with_picture?: string | null;
  /** What they wear from the Rays shop, when Orien Network sends it with the list. */
  with_look?: Look | null;
  listing_title?: string | null; blocked: boolean; listing?: number | null;
  buying?: boolean; price?: string; unit?: string;
}
/** A crew's chat is drawn as the crew's hexagon. */
export type CrewEmblem = { emblem: string; colour?: string | null; animated?: boolean };
export interface Group extends Summary { name: string; count: number; crew?: CrewEmblem | null;
  /** Up to three other members, for the group's picture. */
  faces?: Person[] }

export interface Thread {
  messages: Message[];
  reactions?: string[];
  more?: boolean;
  you?: (Person & { verified: boolean; banned: boolean }) | null;
  me?: number;
  group?: Pick<Group, 'id' | 'name' | 'count'> & { max?: number; admin?: boolean };
  members?: Person[];
  typing?: boolean | Person[];
  here?: { count: number; people: Person[] };
  version?: number;
  /** Set here, not by the Market: an older stretch of the group chat, with newer messages past its end. */
  ahead?: boolean;
  changed?: (Message | { id: number; removed: true })[];
  conversation?: Conversation;
  /** In a direct chat, what each side wears from the Rays shop, by account id. */
  looks?: Record<string, Look | null>;
  /** The group chat's live shout. An older Market leaves it out: none. */
  shout?: Shout | null;
}
/** A post in Orien Announcements. It has no author: the channel itself posts it. */
export interface Announcement { id: number; body: string; pictures: string[]; created: number; edited: boolean }
/** Oldest first, the newest 50 unless `before` asks for earlier ones. */
export interface Announcements { messages: Announcement[]; more: boolean; can_post: boolean; read: number; latest: number }
export interface AnnouncementSummary { latest: Announcement | null; unread: number; can_post: boolean }
export interface Inbox {
  me: number | null;
  name: string | null;
  room: Thread;
  roomRead?: number;
  groupsOff?: boolean;
  /** Your Orien, under the group chat; null before adopting. */
  pet?: PetSummary | null;
  /** The Market can't keep Oriens yet. */
  petsOff?: boolean;
  /** Orien Announcements, under the group chat; missing where the Market has none yet. */
  announcements?: AnnouncementSummary | null;
  conversations: Conversation[];
  groups: Group[];
}
export type Attachment = { data: string; uploaded?: string };
export type Draft = { body: string; consolidate?: boolean; photos?: Attachment[]; gif?: Gif; edit?: { id: number; original: string }; reply?: { id: number; author: string; body: string }; sending?: boolean; issue?: string;
  /** Shout mode in the group chat: the next message is sent as a shout, for these Rays (0 when free). */
  shout?: { rays: number; minutes: number };
  /** A send effect you own ("send-confetti"), carried by the next message sent. */
  effect?: string };
export type ThreadRow = {
  chat: Chat; name: string; picture?: string | null; last?: Message | null; unread?: boolean;
  updated?: number; peer?: number; listing?: string | null; blocked?: boolean; count?: number; look?: Look | null;
  crew?: CrewEmblem | null;
  /** A group's picture: whose faces to draw, the front one first. */
  faces?: Person[];
  /** The Orien row: its face, or null for the egg. */
  pet?: PetSummary | null;
};
export type MessageQuery =
  | { kind: 'inbox' | 'status' }
  | { kind: 'world'; district?: number }
  | { kind: 'thread'; chat: Chat; before?: number; cursor?: Cursor; open?: boolean }
  /** Through all of the group chat, or of a private group. `before` goes on from an earlier answer's `next`.
   *  `lang`: kept translations into it count too. */
  | { kind: 'search'; chat: Chat; term: string; before?: number; lang?: string }
  | { kind: 'people'; term: string; room?: boolean };
/** What came after a message, and what changed since a version. `few`: only the changes are wanted. */
export type Cursor = { after: number; changes: number; few?: boolean };
export type TextRequest = { viewer: number; chat: Chat; body: string; replyTo?: number; gif?: Gif; pictures?: string[];
  /** Group chat only: send it as a shout. If the shout can't start, nothing is sent. */
  shout?: boolean;
  /** A send effect the sender owns ("send-confetti"), played for everyone as it lands. */
  effect?: string;
  /** A sticker goes out on its own: an empty body, nothing attached, maybe a reply. */
  sticker?: StickerMood;
  /** The message's own id, kept across Try again, so Orien Network posts it once. */
  clientId?: string };
export type Receipt = { id: number; consolidate?: boolean; conversation?: number | null; bot?: string | boolean;
  /** For a message sent as a shout: the shout it started, or null with `shout_error` when someone
   *  else's started first and it went out as a normal message. Missing: the Market can't shout yet. */
  shout?: Shout | null; shout_error?: string };
export type Notice = { conversation: number; message: number };
export type Status = { notice?: Notice; me: number | null; privateUnread: number; roomRead: number; latest?: number; mine?: boolean };
export type Action =
  | { kind: 'contact'; address: string }
  | { kind: 'read'; id: number }
  | { kind: 'typing'; chat: Chat; on: boolean }
  | { kind: 'edit'; chat: Chat; id: number; body: string }
  | { kind: 'remove'; chat: Chat; id: number }
  /** `super` super reacts: it costs Rays and plays a burst for everyone. */
  | { kind: 'react'; chat: Chat; id: number; emoji: string; super?: boolean }
  | { kind: 'report'; target: 'account' | 'room'; id: number; reason: string }
  | { kind: 'block'; id: number; on: boolean }
  | { kind: 'clear' | 'profile' | 'listing' | 'post' | 'envelope'; id: number }
  | { kind: 'create'; name: string; members: string[] }
  | { kind: 'rename' | 'add'; id: number; name: string }
  | { kind: 'kick'; id: number; member: number }
  | { kind: 'admin'; id: number; member: number; on: boolean }
  | { kind: 'ban'; id: number; on: boolean }
  | { kind: 'bans' | 'envelopes' | 'config' | 'wheel' | 'spin' | 'translation' }
  /** Whether you can shout now and its price; end the live shout (the Founder and the shouter). */
  | { kind: 'shout' | 'shoutend' }
  /** Shout one of your own group chat messages. */
  | { kind: 'shoutmessage'; id: number }
  | { kind: 'preference'; on: boolean }
  | { kind: 'translate'; chat: Chat; ids: number[]; lang: string }
  | { kind: 'gifs'; term: string; page: number }
  | { kind: 'upload'; data: string }
  | { kind: 'claim'; id: number; wallet: string }
  | { kind: 'gift'; chat: Chat; from: string; seq: string; orn: string; shares: number }
  | { kind: 'link'; url: string }
  | { kind: 'pet'; tz: number; open: boolean; lang: string }
  | { kind: 'pethistory'; before?: number }
  | { kind: 'petsay'; body: string; tz: number; lang: string }
  /** Paid with settled Rays, or free for the shop's own accounts (no `rays`). */
  | { kind: 'petorder'; item: 'adopt' | 'food'; meals: number; rays?: boolean; tz: number }
  | { kind: 'petname'; name: string; tz: number; lang: string }
  /** The Orien in Messages, or `id` (one at home), or `all` that can eat now. */
  | { kind: 'petfeed'; tz: number; lang: string; id?: number; all?: boolean }
  /** Home Orien `id` comes to Messages; the one there goes home. */
  | { kind: 'petactive'; id: number }
  | { kind: 'worldhelp'; district: number; project: string; day: number }
  | { kind: 'petforget'; id?: number }
  /** The owner's own edit of what their Orien remembers; empty clears it. */
  | { kind: 'petmemory'; memory: string }
  | { kind: 'announcements'; before?: number }
  | { kind: 'announce'; body: string; pictures?: string[] }
  | { kind: 'announceedit'; id: number; body: string }
  | { kind: 'announceremove'; id: number }
  | { kind: 'announceread'; upto: number }
  /** The adventure's map, your Oriens and lenders, and today's battle Rays. `tz` as pets send it. */
  | { kind: 'adventure'; tz: number }
  /** A team of 1 to 3, front first, at most 2 borrowed. */
  | { kind: 'battlestart'; chapter: number; stage: number; team: Member[] }
  /** `round` must be the battle's current round; `picks` are hand uids in play order (none passes). */
  | { kind: 'battleround'; id: number; round: number; picks: number[] }
  | { kind: 'battleleave' | 'battle'; id: number };
export interface EnvelopeConfig {
  address: string; min_orn: string; min_share: string; max_shares: number; allowance_per_mille: number; hours: number;
}
interface Results {
  /** A super reaction also answers the settled Rays left. */
  react: { on: boolean; super?: boolean; balance?: number };
  contact: Person;
  create: { id: number };
  profile: { account: Person; takes_messages?: boolean; swaps_done?: number; wallets?: unknown[] };
  listing: { listing: { title: string; description: string; pictures?: string[] } };
  post: { post: SharedPost; replies: SharedPost[] };
  bans: { bans: (Person & { account: number })[] };
  translation: { on: boolean };
  translate: { translations: Record<string, string | null> };
  gifs: { gifs: Gif[]; next: number | null };
  upload: { name: string };
  config: EnvelopeConfig;
  envelope: Envelope;
  envelopes: { envelopes: Envelope[] };
  claim: { envelope: Envelope; got: string; wallet: string };
  wheel: Wheel;
  spin: Wheel;
  pet: PetState;
  pethistory: { messages: PetMessage[]; more: boolean };
  petsay: PetSaid;
  petorder: { order: null; state?: PetState };
  petname: PetSaid;
  petfeed: PetSaid;
  petactive: { state: PetState };
  worldhelp: import('../features/orienverse/world.ts').Projects;
  petforget: PetState;
  petmemory: PetState;
  announcements: Announcements;
  announce: { id: number };
  shout: ShoutInfo;
  shoutmessage: { shout: Shout };
  shoutend: { ended: boolean };
  adventure: Adventure;
  battlestart: BattleResponse;
  battleround: BattleResponse;
  battleleave: BattleResponse;
  battle: BattleResponse;
}
export type Result<K> = K extends keyof Results ? Results[K] : unknown;
export type Act = <A extends Action>(action: A) => Promise<Result<A['kind']>>;
export interface Messenger {
  // No remote frames in the offline preview.
  youtube?: 'orien' | 'direct';
  inbox(viewer: number | null): Promise<Inbox>;
  savePostcard?(png: string): Promise<boolean>;
  world?(viewer: number | null, district?: number): Promise<import('../features/orienverse/world.ts').WorldResponse>;
  status(): Promise<Status>;
  thread(viewer: number | null, chat: Chat, before?: number, cursor?: Cursor, open?: boolean): Promise<Thread>;
  /** Newest first. 'not-found' from a Market that can't search chats yet. */
  search?(viewer: number | null, chat: Chat, term: string, before?: number, lang?: string): Promise<{ messages: Message[]; next?: number | null }>;
  people(viewer: number, term: string, room?: boolean): Promise<{ people: Person[] }>;
  action<A extends Action>(viewer: number | null, action: A): Promise<Result<A['kind']>>;
  send(request: TextRequest): Promise<Receipt>;
  picture?(name: string): Promise<string>;
}

export function chatKey(chat: Chat) {
  return chat.kind === 'room' || chat.kind === 'pet' || chat.kind === 'announcements' ? chat.kind : chat.kind + ':' + chat.id;
}

// Both the sidebar dot and the Unread filter use the same per-thread decision.
// An inbox response can predate a reply already displayed in the open chat.
export function threadUnread(row: ThreadRow, current: string, seen: Record<string, number>, room: { muted: boolean; read: number }) {
  const key = chatKey(row.chat);
  if (key === current) return false;
  if (row.chat.kind === 'room') return !room.muted && !row.last?.mine && (row.last?.id ?? 0) > room.read;
  return !!row.unread && (!row.last || (seen[key] ?? 0) < row.last.id);
}

/** An Orien's message as the Messages list shows it. Notes are the Market's
 *  own English, shown translated. */
export function petMessage(message: PetMessage): Message {
  return { id: message.id, created: message.at, body: message.body, mine: message.mine, kind: message.kind === 'note' ? 'note' : 'text' };
}

/** An announcement as the Messages list and its content show it. As in the
 *  chats, pictures with words are a text message, so the words show and translate. */
export function announcementMessage(post: Announcement): Message {
  return { id: post.id, created: post.created, body: post.body, kind: post.pictures.length && !post.body ? 'photo' : 'text',
    edited: post.edited ? 1 : undefined, pictures: post.pictures.map(name => ({ name, width: 0, height: 0 })) };
}

/** Whose pictures make up a group's icon: whoever wrote last in front, then the
 *  others, three at most. You are among them only in a group of three, where everyone fits.
 *  The phone app does the same (grpFaces in ui/index.html). */
export function groupFaces(group: Pick<Group, 'faces' | 'last' | 'count'>, you: Person | null): Person[] {
  const { last, count, faces: others = [] } = group;
  const me = count === 3 && others.length === 2 ? you : null;
  const writer = !last || last.kind === 'system' ? null : last.mine ? me : last.author;
  const faces: Person[] = [];
  for (const person of [writer, ...others, me]) {
    if (person?.name && (person === me || person.id !== you?.id) && !faces.some(face => face.name === person.name)) faces.push(person);
  }
  return faces.slice(0, 3);
}

export function rows(inbox: Inbox, room: string, adopt?: string, channel?: string): ThreadRow[] {
  const you = inbox.me ? { id: inbox.me, name: inbox.name ?? inbox.room.you?.name ?? '', picture: inbox.room.you?.picture } : null;
  const others: ThreadRow[] = [
    ...inbox.conversations.map(c => ({
      chat: { kind: 'direct' as const, id: c.id }, name: c.with_name, peer: c.with, picture: c.with_picture, look: c.with_look,
      last: c.last, updated: c.updated, unread: c.unread, listing: c.listing_title, blocked: c.blocked,
    })),
    ...inbox.groups.map(g => ({
      chat: { kind: 'group' as const, id: g.id }, name: g.name, count: g.count, crew: g.crew, faces: groupFaces(g, you),
      last: g.last, updated: g.updated, unread: g.unread,
    })),
  ];
  const last = newestTalk(inbox.room.messages);
  // Your Orien sits right under the group chat, or its egg until you adopt one.
  const pet: ThreadRow[] = inbox.me && adopt && (inbox.pet !== undefined || inbox.petsOff) ? [{
    chat: { kind: 'pet' }, name: inbox.pet?.name ?? adopt, pet: inbox.pet ?? null,
    last: inbox.pet?.last ? petMessage(inbox.pet.last) : null, updated: inbox.pet?.last?.at, unread: !!inbox.pet?.unread,
  }] : [];
  // Orien Announcements sits directly under the group chat, above your Orien.
  const news = inbox.announcements;
  const announcements: ThreadRow[] = news && channel ? [{
    chat: { kind: 'announcements' }, name: channel, last: news.latest ? announcementMessage(news.latest) : null,
    updated: news.latest?.created, unread: news.unread > 0,
  }] : [];
  return [{ chat: { kind: 'room' }, name: room, last, updated: last?.created }, ...announcements, ...pet,
    ...others.sort((a, b) => (b.updated ?? 0) - (a.updated ?? 0))];
}

export function messageText(message: Message, t: (key: Label) => string): string {
  if (message.kind === 'deleted') return t('message removed');
  if (message.kind === 'system') return crewNotice(message.body, t);
  if (message.crew) return message.crew.name + ' · ' + crewWin(message.crew.goal, message.crew.rays, t);
  if (message.kind === 'note') return t(message.body as Label);
  if (message.kind === 'request') return t('Payment request');
  if (message.kind === 'paid') return t('Marked as paid');
  if (message.kind === 'envelope' || message.envelope) return t('Sent a red envelope');
  if (message.sticker) return t('Sent a sticker');
  if (message.kind === 'gif' || message.gif) return t('Sent a GIF');
  if (message.kind === 'photo' || message.pictures?.length) return message.body && message.body !== 'Photo' ? message.body : t('Sent a picture');
  const tube = sharedVideo(message.body);
  const piece = sharedPiece(message.body);
  const offer = sharedOffer(message.body);
  if (offer) return offer.caption || t('Shared an Exchange offer');
  const mini = sharedApp(message.body);
  if (mini) return mini.caption || t('Shared an app');
  const post = linkedPost(message.body);
  if (post) return post.caption || t('Shared a post');
  return tube ? tube.caption || t('OrienTube video') : piece ? piece.caption || t('Shared a collectable') : message.body;
}

// The inbox summary can replace a caption with "Sent a GIF". Search the
// original and translated words independently of that summary.
export function matchesMessage(message: Message, query: string,
  translated?: (id: number) => string | null | undefined, author?: string, summary?: string,
  /** A shared post's words in the reader's language. */ spoken?: (post: number) => string | null | undefined): boolean {
  // Several words can be anywhere in it, in any order.
  const words = query.split(/\s+/).filter(Boolean);
  if (words.length > 1) return words.every(word => matchesMessage(message, word, translated, author, summary, spoken));
  const contains = (text?: string | null) => !!text?.toLowerCase().includes(query);
  const named = (name?: string | null) => !!name && contains('@' + name);
  if (named(message.author?.name) || named(author) || contains(summary)) return true;
  if (message.kind === 'deleted') return false;
  if (contains(message.body) || contains(translated?.(message.id))) return true;
  const quote = message.reply_to;
  if (quote && quote.kind !== 'deleted' && (contains(quote.body) || contains(translated?.(quote.id)))) return true;
  return !!message.post && !message.post.gone && (contains(message.post.body) || contains(spoken?.(message.post.id)));
}

// A fresh page replaces the overlapping range, including edits and removals.
// Keep older pages only if there is no gap between the two reads.
export function mergeThread(previous: Thread | undefined, page: Thread, older = false): Thread {
  if (!previous) return page;
  if (!older && page.changed) {
    const changes = new Map(page.changed.map(change => [change.id, change]));
    const kept = previous.messages.flatMap(message => {
      const update = changes.get(message.id);
      return !update ? [message] : 'removed' in update ? [] : [update];
    });
    const after = previous.messages.at(-1)?.id ?? 0;
    const added = page.messages.filter(message => message.id > after);
    // Most reads bring nothing new. The same list then says so, and no message is worked out again.
    const same = !added.length && kept.length === previous.messages.length && kept.every((message, i) => message === previous.messages[i]);
    return { ...page, changed: undefined, more: previous.more, ...previous.ahead && { ahead: true },
      messages: same ? previous.messages : [...kept, ...added] };
  }
  if (older) {
    const first = previous.messages[0]?.id ?? Infinity;
    const earlier = page.messages.filter(m => m.id < first);
    // Stop if a repeated or empty page didn't advance the history cursor.
    return { ...previous, more: earlier.length > 0 && page.more, messages: [...earlier, ...previous.messages] };
  }
  const first = page.messages[0]?.id;
  if (page.more && first && previous.messages.some(m => m.id === first)) {
    const prefix = previous.messages.filter(m => m.id < first);
    if (prefix.length) return { ...page, more: previous.more, messages: [...prefix, ...page.messages] };
  }
  return page;
}

/** Messages an open chat keeps once it has grown past twice this, while its reader is at the newest. */
export const KEEP_MESSAGES = 300;
/** A chat left open for days, less its oldest messages: they are read again when someone scrolls back to them. */
export function trimThread(page: Thread): Thread {
  return page.messages.length > KEEP_MESSAGES * 2 && !page.ahead
    ? { ...page, more: true, messages: page.messages.slice(-KEEP_MESSAGES) } : page;
}

export function submitOnEnter(event: Pick<KeyboardEvent, 'key' | 'isComposing' | 'shiftKey' | 'keyCode'>) {
  return event.key === 'Enter' && !event.shiftKey && !event.isComposing && event.keyCode !== 229;
}
