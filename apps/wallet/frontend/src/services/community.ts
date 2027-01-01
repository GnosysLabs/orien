import { postingProblem } from './posting.ts';
import type { NexusBoard, Feeds } from '../features/nexus/board.ts';
// Public Network data only. A request has one specific result, and the
// desktop resolves the signed-in viewer separately from the selected wallet.
export type Filter = 'foryou' | 'people' | 'following' | 'network';
export type List = 'followers' | 'following';
// What someone wears from the Rays shop: item ids by slot (see features/looks).
/** What someone wears, by slot; `gem` is set for anyone who owns a collectable. */
export type Look = Partial<Record<Slot, string | null>> & { gem?: string };
export type Face = { name: string; picture?: string | null; banner?: string | null; badges?: string[]; look?: Look | null };
/** Someone a post names with @. OrienBot and Oriens are drawn as on their own messages. */
export type Named = Face & { id?: number; bot?: boolean; pet?: import('./pets.ts').PetFace | null };
export type Person = Face & {
  passportCover?: string;
  passportPages?: import('../features/passport/exchange.ts').PublicPages;
  passportStamp?: import('../features/passport/personal.ts').Design;
  id: number; bio?: string; you?: boolean; you_follow?: boolean; tip_to?: string | null;
  verified?: boolean; wallet_verified?: boolean; created?: number;
  contact?: { x?: string; telegram?: string; discord?: string };
};
export type Stats = { rank: number; mined: string; streak: number };
export type Miner = Stats & { name?: string | null; address?: string; picture?: string | null };
export type Social = {
  followers: number; following: number; posts: number; you_follow: boolean; follows_you?: boolean;
  known?: { people: Person[]; count: number }; photos?: Photo[]; similar?: Person[];
};
export type Operator = {
  account: string; own_stake: string; staked_behind: string; stakeable: boolean; backers: number;
  commission_set: boolean | null; commission_percent: string;
  /** What it says about itself, and how many of its latest checkpoints it agreed on. */
  profile?: { name?: string; bio?: string } | null; served?: number; agreed?: number;
};
export type Profile = {
  account: Person & { wallet?: string | null }; wallets: { address: string; name?: string }[]; mining?: Stats | null;
  takes_messages?: boolean; blocked?: boolean;
  /** A collectable they show on their profile. */
  featured?: { collection: string; n: number };
  /** Every collectable they own. */
  collectables?: { collection: string; n: number }[];
};
export type Viewer = Person & { verified: boolean; stats?: Stats | null; social: Social };
export type Board = { you: Viewer | null; board: { miners: Miner[] } | null };
export type Tag = { tag: string; posts: number };
export type Photo = { name: string; width?: number; height?: number };
export type Gif = { id: string; url: string; preview: string; width: number; height: number };
export type Poll = {
  options: { text: string; votes: number | null }[]; total: number;
  ends: number; closed: boolean; voted: number | null;
};
/** A reaction chip. Only with super reactions: how many people super
 *  reacted with it, when the newest was (unix seconds), and whether you did. */
export type Reaction = {
  emoji: string; count: number; me: boolean; names?: string[];
  super?: number; super_at?: number; super_me?: boolean;
};
/** One collectable as the Market shows it; prices are ORN's smallest units. */
export type CollectableRow = { n: number; picture?: string | null; owner: string | null; price: number | string | null; mine: boolean; held: boolean; featured?: boolean };
export type Tips = { count: number; orn: number | string };
export type Story = {
  miners?: number | (Partial<Face> & { address?: string })[]; count?: number; epoch?: number;
  from?: number; before?: number; orn?: number; hours?: number; day?: string; share?: number;
  seats?: number; miner?: Partial<Face> & { address?: string }; mined?: string; total?: string;
};
export type Post = {
  id: number; kind: string; created: number; body: string; feed_id?: number;
  hidden?: boolean; author?: Person | null; subject?: Person | null; data?: Story;
  parent?: number | null; reply_to?: number | null; replies?: number; mine?: boolean;
  /** Whom it names with @: their names, and from a Market that says so, who they are. */
  mentions?: string[]; named?: Named[];
  pictures?: Photo[]; gif?: Gif; poll?: Poll;
  link?: { url: string; image?: Photo; title?: string; description?: string; site?: string };
  quote?: Quote; reposted?: boolean; reposts?: number; reposted_by?: Person; reposted_mine?: boolean;
  /** Made in the meme maker (features/memes). */
  meme?: import('../features/memes/meme.ts').Meme;
  reposters?: { count: number; people: Person[] }; reactions?: Reaction[]; tips?: Tips; rays?: number;
  /** On a post in a People page's `spotlight` list: when its time on top began and ends. */
  spotlight?: { starts: number; ends: number };
};
export type Quote = (Post & { gone?: false }) | { gone: true };
export type NewPost = {
  body: string; parent?: number; reply_to?: number; quote?: number; pictures?: string[]; gif?: Gif;
  poll?: { hours: number; options: string[] };
  meme?: import('../features/memes/meme.ts').NewMeme;
};
export type Draft = {
  body: string; photos: { data: string; name?: string; ratio?: number }[]; gif?: Gif;
  poll?: NewPost['poll']; quote?: Post; sending?: boolean; error?: string;
};
export type Query = { only: Filter; tag?: string; about?: string };
/** `spotlight` comes only with the first page of For you and People: the posts paid to stay on top, newest first. */
export type Page = { posts: Post[]; more: boolean; max?: number; reactions?: string[]; spotlight?: Post[]; ranked?: boolean;
  /** For you: when the Market ranked it, by its own clock. */
  at?: number };

/** For you holds people's posts only, never the network's. */
export const peopleOnly = (page: Page): Page => ({ ...page, posts: spread(page.posts.filter(p => p.kind === 'post')) });

/** One person's posts at least four places apart, where others are left to
 * fill the gap: never the same author twice in a row. */
export function spread(posts: Post[], gap = 4): Post[] {
  const rest = [...posts], out: Post[] = [];
  while (rest.length) {
    const recent = out.slice(-gap).map(p => p.author?.name);
    const i = rest.findIndex(p => !recent.includes(p.author?.name));
    out.push(...rest.splice(i < 0 ? 0 : i, 1));
  }
  return out;
}
export type Thread = { post: Post | null; replies: Post[] };
export type Search = { people: Face[]; tags: Tag[]; posts: Post[] };
export type Notice = {
  kind: string; time: number; text?: string; unseen?: boolean; people?: Face[]; others?: number;
  emojis?: string[]; reply?: boolean; post?: number; post_kind?: string;
  /** A reaction that was a super reaction. */
  super?: boolean;
  /** An OrienTube video by someone they follow. */
  video?: string;
  conversation?: number; message?: number; listing?: string; name?: string | null; picture?: string | null; orn?: number;
  /** A validator they staked behind that stopped: its account, and how. `name` and `picture` are the validator's. */
  validator?: string; why?: 'left' | 'down';
  /** A trade on the person's own order: which it was, how far it got, and what was paid (lamports, or sats). */
  side?: 'sell' | 'buy'; state?: 'taken' | 'done'; coin?: string; amount?: number;
};
export type Rays = {
  active: boolean; eligible?: boolean; reason?: string; streak: boolean[]; today: number; daily_cap: number;
  balance: number; pending: number;
  settles?: number | null; hold_days?: number; spendable?: number;
  events: { id: number; kind: string; from?: Face; rays: number; target: number; at: number; status: string; reason?: string }[];
  payouts: { id: number; at: number; rays: number; orn: string; status: string }[];
  shop?: { id: number; item: string; rays: number; orn?: string | null; at: number; to?: Face | null; from?: Face | null }[];
  /** Adopting and food for an Orien paid with Rays. */
  pets?: { id: number; kind: 'adopt' | 'food' | string; meals: number; rays: number; at: number }[];
  /** Shouts in the group chat, newest first: their words, and 0 Rays for the free accounts. */
  shouts?: { id: number; at: number; rays: number; message?: number; body?: string; ended?: boolean }[];
  gave?: { id: number; rays: number; to: string }[];
  /** The last super reactions you sent, newest first; `rays` is 0 for the free accounts. */
  supers?: { id: number; emoji: string; place: 'room' | 'dm' | 'group' | 'post' | string; target: number; rays: number; at: number }[];
  super_price?: number;
  /** The free accounts spend nothing in the shop or on super reactions. */
  free?: boolean;
  /** Posts put in the spotlight (rays is 0 for the free accounts). */
  spotlights?: { id: number; post: number; hours: number; rays: number; at: number }[];
  /** Paid with Rays in mini apps, newest first: by the person, or (`got`) by someone in an app they made.
   *  `app` is the app's id and `name` what it is called; `item` is what it was for, in the app's words. */
  apps?: { id: string; app: string; name: string; item: string; rays: number; got: boolean; at: number }[];
};
/** What came in through an app they made since the last look. None on a first look: those aren't news. */
export function newSales(previous: Rays | undefined, next: Rays) {
  const known = previous?.apps;
  return known ? (next.apps ?? []).filter(row => row.got && !known.some(old => old.got && old.id === row.id)) : [];
}
/** Putting one of your posts on top of People. The desktop sends `price` as a string. */
export type SpotlightStatus = {
  price: number | string; hours: number[]; max: number; live: number; next_free: number | null;
  mine: { post: number; ends: number } | null; balance: number; free: boolean; eligible: boolean; reason: string | null;
};
/** Where items are worn: seven on you, five on your Orien (the AI pet), and
 *  the skins of the lucky wheel you spin and the red envelopes you send.
 *  A send effect is kept, not worn: it is picked for a message as it is sent.
 *  A sticker pack is kept too: its stickers are sent in chats (pets/stickers.ts). */
export type Slot = 'name' | 'font' | 'size' | 'frame' | 'bubble' | 'emblem' | 'effect' | 'hat' | 'face' | 'neck' | 'back' | 'aura' | 'wheel' | 'envelope' | 'send' | 'stickers';
export type Shop = {
  items: { id: string; slot: Slot; price: number; owned: boolean; gift_from?: string }[];
  worn: Look | null; balance: number; on_hold?: number; free: boolean; eligible: boolean;
  /** What your Orien has on, and your Orien to dress (null without one; absent from an older Market). */
  outfit?: Look | null; orien?: { seed: number; stage: import('../features/pets/orien.ts').Stage; evo?: import('../features/pets/orien.ts').Evo; name: string | null } | null;
};

export type MessageTarget = { person: Person } | { conversation: number } | { room: number };

// Crews (Market crews.rs). Amounts of ORN are whole-ORN strings.
// Stable Market identifiers. full_house tracks participation, stake_more tracks returns.
export interface CrewValidator {
  address: string; name: string | null; held: string; current: string; extra_orn?: number;
}
export type CrewGoal = {
  goal: 'recruit' | 'together' | 'clock' | 'full_house' | 'stake_hold' | 'stake_spread' | 'stake_more';
  done: number; target: number; met: number | null; rays: number;
  earned?: number; pending?: number; bonus?: CrewGoal; previous?: number; confirmed?: number; perfect?: boolean;
  slots?: ('covered' | 'future' | 'unrecorded' | 'missed')[]; day?: number; best?: number;
  holders?: number; open?: number; split?: number[]; balanced?: boolean; validator_stakes?: CrewValidator[];
  milestone?: { done: number; target: number; deadline: number };
};
export type CrewSummary = {
  id: number; name: string; slug: string; motto: string; emblem: string; public: boolean; level: number;
  tag: string | null; colour: string | null; animated: boolean; created: number; founder: string | null;
  members: number; seats: number; full: boolean; hours: number; mined: string; mining: number; recruits: number; goals_total?: number; staked: string; validators: number;
  // `left` and `goals_total` are missing from a Market that hasn't counted goals yet.
  next_level: { level: number; recruits: number; goals?: number; left?: number; seats: number } | null;
  rank?: number; crews?: number; group?: number | null; faces?: (Face & { id: number })[]; goals?: CrewGoal[];
};
export type CrewMember = Face & {
  id: number; captain: boolean; founder: boolean; joined: number; invited_by: string | null;
  hours: number; mined: string; staked: string; validators: number; mining: boolean; brought: number; new_miner: string | null; you: boolean;
};
export type CrewInviteRow = Face & {
  id: number; joined: number; status: 'mining' | 'counted' | 'expired' | 'left' | 'shared';
  counted: number | null; hours: number; stake_hours?: number; earned?: number; needs: number; until: number;
};
export type CrewPage = {
  week: { starts: number; ends: number }; rays_week: number; weekly_cap: number;
  emblems: string[]; colours: string[]; levels: { goals?: number; recruits: number; seats: number }[];
  crew: CrewSummary | null;
  // Without a crew:
  can_start?: boolean; reason?: string | null; wait?: { crew: string; until: number } | null;
  // In one:
  captain?: boolean; link?: string; code?: string; goals?: CrewGoal[]; members?: CrewMember[];
  invites?: CrewInviteRow[]; active_hours?: number;
};
/** A leaderboard row: private crews come without their slug. */
export type CrewBoardRow = Omit<CrewSummary, 'slug'> & { slug: string | null; goals_met: number; active?: number };
export type CrewList = { crews: CrewSummary[]; top: CrewBoardRow[]; board?: CrewBoardRow[]; participation?: CrewBoardRow[]; count: number; yours?: string | null };
export type CrewInvite = CrewSummary & { inviter: Face & { id: number }; code: string; recruit_hours: number; window_hours: number };
export type CrewEdit = { name?: string; motto?: string; emblem?: string; public?: boolean; tag?: string; colour?: string };

export type CommunityRequest =
  | { kind: 'passport'; change?: import('../features/passport/exchange.ts').StampChange }
  | { kind: 'stamp_inbox' }
  | { kind: 'nexus'; markets: boolean; news: boolean; cities: string[]; directory: boolean }
  | { kind: 'nexus_read'; source: import('../features/nexus/live.svelte.ts').Source }
  | { kind: 'nexus_youtube'; channel: string }
  | { kind: 'nexus_board' | 'nexus_articles' }
  | { kind: 'nexus_save'; revision: number; board: NexusBoard }
  | { kind: 'nexus_alert'; symbol: string; above: boolean; usd: number }
  | { kind: 'board' | 'tags' | 'suggested' | 'blocked' | 'notices' | 'seen' | 'rays' | 'shop' | 'preference' | 'validators' | 'spotlight' | 'troupe' }
  | { kind: 'spotlight_buy'; post: number; hours: number }
  | { kind: 'buy'; item: string; to?: number }
  | { kind: 'gift_for'; id: number }
  | { kind: 'wear'; slot: Slot; item: string | null }
  // For you is ranked: it pages by `skip`, with `at` kept from its first page,
  // and `mix`, a number picked for each visit so no two read the same.
  | ({ kind: 'feed'; before?: number; at?: number; skip?: number; mix?: number } & Query)
  /** Posts that were on screen: For you starts with the others next time. */
  | { kind: 'saw'; ids: number[] }
  | { kind: 'thread' | 'social' | 'delete' | 'repost'; id: number }
  | { kind: 'search' | 'members'; term: string }
  | { kind: 'profile'; name: string }
  | { kind: 'list'; id: number; which: List }
  | { kind: 'translate'; lang: string; ids: number[] }
  | { kind: 'set_translation'; on: boolean }
  | { kind: 'gifs'; term: string; page: number }
  | { kind: 'upload'; data: string }
  | { kind: 'publish'; post: NewPost }
  | { kind: 'vote'; id: number; option: number }
  /** `super` super reacts: it costs Rays and plays a burst for everyone. */
  | { kind: 'react'; id: number; emoji: string; super?: boolean }
  | { kind: 'share'; id: number; body: string }
  | { kind: 'follow'; id: number; on: boolean }
  | { kind: 'block'; id: number; block: boolean }
  | { kind: 'report'; id: number; target: 'account' | 'post'; reason: string }
  | { kind: 'tip'; id: number; from: string; seq: number }
  | { kind: 'collectable_catalog'; review?: boolean }
  | { kind: 'collectables'; collection: string }
  | { kind: 'collectable_price'; collection: string; n: number; orn: number | null }
  | { kind: 'collectable_feature'; collection: string | null; n: number | null }
  | { kind: 'collectable_hold'; collection: string; n: number }
  | { kind: 'collectable_buy'; collection: string; n: number; from: string; seq: number }
  | { kind: 'open'; url: string }
  | { kind: 'crew' }
  | { kind: 'crews'; term: string }
  | { kind: 'crew_invite'; code: string }
  | { kind: 'crew_start'; name: string; motto: string; emblem: string; colour?: string; public: boolean }
  | { kind: 'crew_join'; code?: string; crew?: string }
  | ({ kind: 'crew_edit' } & CrewEdit)
  | { kind: 'crew_leave' }
  | { kind: 'crew_member'; id: number; remove: boolean; captain?: boolean }
  | { kind: 'sign_out' };

export type Results = {
  passport: import('../features/passport/exchange.ts').Journal;
  stamp_inbox: { viewer: number; count: number; unreadStamps?: string[] };
  nexus_read: unknown;
  nexus_youtube: { id: string; name: string; videos: { id: string; title: string; date: string }[] };
  nexus: Feeds; nexus_board: { revision: number; board: NexusBoard | null };
  nexus_save: { saved: boolean; revision: number }; nexus_alert: unknown;
  nexus_articles: { articles: { slug: string; title: string; published: number }[] };
  board: Board; feed: Page; thread: Thread; search: Search; tags: { tags: Tag[] };
  validators: { validators: Operator[] };
  suggested: { people: Person[] }; members: { members: Face[] }; profile: Profile;
  social: Social; list: { people: Person[] }; blocked: { blocked: Person[] };
  notices: { notices: Notice[] }; seen: unknown; saw: unknown; rays: Rays; preference: { on: boolean };
  shop: Shop; buy: Shop; gift_for: { owned: string[] }; wear: Shop;
  troupe: import('../features/memes/meme.ts').Troupe;
  spotlight: SpotlightStatus; spotlight_buy: SpotlightStatus;
  /** `polls`: a poll's answers in its order, null when nothing needed translating. A Market from before them sends none. */
  translate: { translations: Record<number, string | null>; polls?: Record<number, string[] | null> }; set_translation: unknown;
  gifs: { gifs: Gif[]; next: number | null }; upload: Photo; publish: { id: number; consolidate?: boolean };
  delete: { removed: boolean }; vote: Poll; react: { on: boolean; super?: boolean; balance?: number }; repost: { reposted: boolean };
  share: { id: number }; follow: Social; block: { blocked: boolean }; report: unknown; tip: Tips; open: unknown;
  collectable_catalog: {
    collections: import('../features/collectables/collections.ts').Collection[];
    now: number;
    reviewer?: number;
    drafts?: import('../features/collectables/collections.ts').Draft[];
  };
  collectables: { items: CollectableRow[] }; collectable_price: { price: number | string | null };
  collectable_feature: { featured: { collection: string; n: number } | null };
  collectable_hold: { price: number | string; until: number; pay_to: string | null }; collectable_buy: { owner: string | null }; sign_out: unknown;
  crew: CrewPage; crews: CrewList; crew_invite: CrewInvite; crew_start: CrewPage; crew_join: CrewPage;
  crew_edit: CrewPage; crew_leave: CrewPage; crew_member: CrewPage;
};
export interface CommunityClient {
  request<R extends CommunityRequest>(viewer: number | null, request: R): Promise<Results[R['kind']]>;
  picture(name: string): Promise<string>;
  draftMedia?(asset: {viewer: number; id: string; revision: number; n: number; file: string}): Promise<ArrayBuffer | number[]>;
  offline?: boolean;
  simulateTip?(amount: string): Promise<{ from: string; seq: number }>;
  refreshAfterTip?(): void;
}

export const headlines: Record<string, string> = {
  record: 'New record', welcome: 'Welcome', milestone: 'Milestone', streak: 'On a streak',
  top_day: 'Top miner of the day', supply: 'ORN mined', validator: 'New validator',
};
export const cursor = (p: Post) => p.feed_id || p.id;
export const visible = (p: Post) => !p.hidden && p.kind !== 'swap';
export const units = (value?: string | number) => (Number(value || 0) / 1e9).toLocaleString(undefined, { maximumFractionDigits: 2 });
export const klipy = (url?: string) => !!url && /^https:\/\/static\d*\.klipy\.com\//.test(url);
/**
 * A link preview's picture as a CSS aspect ratio when it is a wide banner
 * (an OpenGraph card is 1200 × 630), shown whole above the words. Anything
 * squarer, or without a known size, is a small thumbnail beside them.
 */
export function banner(image?: { width?: number; height?: number }) {
  const { width = 0, height = 0 } = image ?? {};
  return width >= 400 && height > 0 && width / height >= 1.3 ? width + ' / ' + height : undefined;
}
/** The shape a lone photo or GIF is drawn in, so no bars sit beside it. */
export function shape(media: { width?: number; height?: number }) {
  return media.width && media.height ? media.width / media.height : 4 / 3;
}
export function video(body: string) {
  return body.match(/https?:\/\/(?:www\.|m\.)?(?:youtube\.com\/(?:watch\?(?:[^\s]*&)?v=|shorts\/|live\/|embed\/)|youtu\.be\/)([A-Za-z0-9_-]{11})(?![A-Za-z0-9_-])/i)?.[1];
}
// Keep punctuation and non-mentions literal. Render as Svelte text, never HTML.
export function linked(text: string, mentions: string[] = []) {
  const parts: { text: string; tag?: string; name?: string; url?: string }[] = [];
  const known = new Set(mentions.map(n => n.toLowerCase()));
  let start = 0;
  for (const hit of text.matchAll(/https?:\/\/[^\s<>"']+|[@#][a-zA-Z0-9_]{1,30}/g)) {
    const i = hit.index!;
    const word = hit[0].replace(/[.,;:!?)\]}]+$/, '');
    const name = word.slice(1);
    const url = word.startsWith('http');
    if (!url && i && /[a-zA-Z0-9_@#]/.test(text[i - 1]!)) continue;
    if (word.startsWith('@') && !known.has(name.toLowerCase())) continue;
    if (word.startsWith('#') && !/^[a-zA-Z]/.test(name)) continue;
    if (i > start) parts.push({ text: text.slice(start, i) });
    parts.push({ text: word, ...(url ? { url: word } : word[0] === '@' ? { name } : { tag: name.toLowerCase() }) });
    start = i + word.length;
  }
  if (start < text.length) parts.push({ text: text.slice(start) });
  return parts;
}

/** Whom to offer after an @ in a post or reply: first those `near` (in the conversation or
 *  the feed on screen), then those the Market `found`. Names that start with what's typed
 *  come before names that hold it; never yourself, and each person once. */
export function offers(term: string, near: Face[], found: Face[], you?: string) {
  const find = term.toLowerCase();
  const seen = new Set(you ? [you.toLowerCase()] : []);
  const first: Face[] = [], rest: Face[] = [];
  for (const person of [...near, ...found]) {
    const name = person.name.toLowerCase();
    if (seen.has(name)) continue;
    seen.add(name);
    if (name.startsWith(find)) first.push(person);
    else if (name.includes(find)) rest.push(person);
  }
  return [...first, ...rest].slice(0, 8);
}

export function ready(d: Draft, max: number) {
  const body = d.body.trim();
  if (d.sending || Array.from(body).length > max || (!body && (d.quote || d.poll))) return false;
  if (d.poll && (!d.poll.options[0]?.trim() || !d.poll.options[1]?.trim())) return false;
  return !!(body || d.photos.length || d.gif);
}

export function arrange(replies: Post[]) {
  const present = replies.filter(visible);
  const ids = new Set(present.map(r => r.id));
  const roots = present.filter(r => !r.reply_to || !ids.has(r.reply_to));
  return roots.map(root => ({ root, children: present.filter(r => r.reply_to === root.id) }));
}

// A repost has a different pagination cursor from its original. Even hidden
// rows advance the cursor. Never let duplicate rows create duplicate keys.
// For you dedupes by post id instead: its ranked pages can shift a little.
export function append(existing: Post[], page: Page, key: (p: Post) => number = cursor) {
  if (!Array.isArray(page.posts)) throw 'unavailable';
  const seen = new Set(existing.map(key));
  const posts = [...existing];
  for (const p of page.posts) {
    if (!Number.isSafeInteger(cursor(p)) || seen.has(key(p))) continue;
    seen.add(key(p));
    posts.push(p);
  }
  return { posts, more: page.more && posts.length > existing.length };
}

/** The spotlight posts still on top at `now`. */
export function lit(spotlight: Post[] | undefined, now: number) {
  return (spotlight ?? []).filter(p => visible(p) && (p.spotlight?.ends ?? 0) > now);
}

/** The feed without the posts shown above it in the spotlight. Those also
 *  come at their usual place, for older apps; a plain repost of one carries
 *  the original's id (its own row is feed_id), so it goes too. Quotes stay. */
export function unlit(posts: Post[], spotlight: Post[]) {
  if (!spotlight.length) return posts;
  const ids = new Set(spotlight.map(p => p.id));
  return posts.filter(p => !ids.has(p.id));
}

export function freshPosts(current: Post[], page: Page) {
  const top = current.reduce((n, p) => Math.max(n, cursor(p)), 0);
  return page.posts.filter(p => visible(p) && cursor(p) > top && (!p.mine || p.reposted_by));
}

/** For you's newer first page: the posts in it written since the list on
 * screen was ranked, at `since`. Older ones only changed places. */
export function unseenPosts(current: Post[], page: Page, since = 0) {
  const ids = new Set(current.map(p => p.id));
  return page.posts.filter(p => visible(p) && !ids.has(p.id) && p.created > since && (!p.mine || p.reposted_by));
}

export function problem(e: unknown) {
  const posting = postingProblem(e);
  if (posting) return posting;
  switch (e) {
    case 'not-found': return 'This post or profile is no longer available.';
    case 'recovery': return 'This looks like a recovery phrase. Keep those words private.';
    case 'slow-down': return 'Too many requests. Try again in a moment.';
    case 'unconfirmed': return 'The result is uncertain. Refresh before trying again.';
    case 'moderated': return 'This can’t be posted because it looks like it breaks the Orien Network rules. Change it and try again.';
    case 'checks-down': return 'Posts can’t be checked right now, so nothing was posted. Try again in a few minutes.';
    // Answers, all of them: only no answer may say Orien Network wasn't reached.
    case 'blocked': case 'declined': case 'refused': return 'Orien Network declined this request. Check your account and the content.';
    case 'invalid': return 'Check the text or attachment and try again.';
    case 'they-own': return 'They already have that item, so it wasn’t sent.';
    case 'you-own': return 'You already own that item.';
    case 'short': return 'You need more Rays for this.';
    case 'gift-limit': return 'That’s the most gifts you can send today. Try again tomorrow.';
    case 'buy-limit': return 'That’s the most you can buy today. Try again tomorrow.';
    case 'no-gifts': return 'This person can’t take gifts right now.';
    case 'not-sold': return 'That item isn’t on sale on Orien Network yet. Try again later.';
    case 'cant-shop': return 'Your account can’t shop right now.';
    // The spotlight's refusals, in the Market's own words (each one a label).
    case 'spotlight-own': return 'Only your own posts can be in the spotlight.';
    case 'spotlight-gone': return "That post isn't up any more.";
    case 'spotlight-kind': return "Replies and reposts can't be in the spotlight.";
    case 'spotlight-have': return 'You already have a post in the spotlight.';
    case 'spotlight-full': return 'All 3 spotlights are taken right now.';
    case 'spotlight-hours': return 'Pick 1 to 3 hours.';
    // The sticker pack, bought for yourself before adopting an Orien.
    case 'pet-none': return 'Adopt an Orien to use stickers: they’re of your own Orien.';
    case 'pay-wallet': return 'Pay from one of your verified wallets. Switch wallets, or verify this one in Settings.';
    case 'order-used': return 'That payment number was used for another order. Review the payment again.';
    case 'crew-full': return 'That crew is full. More seats open as it completes weekly goals and levels up.';
    case 'crew-private': return 'That crew is private. Ask a member for their invite link.';
    case 'crew-wait': return 'You left a crew lately. You can join or start another 7 days after leaving.';
    case 'crew-taken': return 'There’s already a crew with that name. Pick another.';
    case 'crew-name': return 'A crew’s name needs 3 to 24 letters, numbers, spaces or \' - . & !';
    case 'crew-link': return 'That invite link isn’t for a crew any more. Ask for a new one.';
    case 'crew-own-link': return 'That’s your own invite link. Send it to a friend.';
    case 'crew-in-one': return 'You’re already in a crew. Leave it first.';
    case 'crew-verify': return 'Verify a wallet first, in Settings › Wallets.';
    case 'crew-captain': return 'Only the crew’s captains can do that.';
    case 'crew-level': return 'Your crew unlocks that at a higher level.';
    case 'signed-out': case 'account-changed': return 'Your Orien Network sign-in changed. Reload Community.';
    default: return 'Couldn’t reach Orien Network. Try again.';
  }
}
