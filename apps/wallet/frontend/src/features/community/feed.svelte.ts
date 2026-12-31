import { Asking } from '../messages/asking.ts';
import { createContext, tick } from 'svelte';
import { GifCache } from '../../services/gifs.ts';
import { rewards, chime, enabled } from './rewards.ts';
import {
  append, cursor, freshPosts, lit, peopleOnly, unseenPosts, problem, ready, unlit, visible, video,
  type Board, type CommunityClient, type CommunityRequest, type Draft, type Filter,
  type List, type Look, type MessageTarget, type Named, type NewPost, type Page, type Person,
  type Post, type Profile, type Query, type Rays, type Results, type Shop, type Slot, type Social, type Tag,
} from '../../services/community.ts';
import { postingTip } from '../../services/posting.ts';
import type { Tip } from './tips.ts';
import type { NewMeme, Remix } from '../memes/meme.ts';
import { typed } from '../memes/reader.ts';
import { drawable } from '../memes/templates.ts';
import type { Display } from '../../preferences.svelte.ts';
import { remember } from '../looks/known.svelte.ts';
import { superBurst } from '../../components/superBurst.ts';
import type { LastShown } from '../../services/lastShown.ts';
import { boosted, learnRays, superProblem, superSending, superSource } from '../looks/supers.svelte.ts';

export type Dialog =
  | { kind: 'photo'; file: string }
  | { kind: 'emoji' | 'share' | 'repost' | 'delete' | 'spotlight'; post: Post }
  | { kind: 'tip'; name: string; picture?: string | null; to: string; post?: Post }
  | { kind: 'gif'; draft: Draft }
  | { kind: 'meme'; from?: Remix }
  | { kind: 'moderate'; person: Person; post?: Post; action?: 'report' | 'block' }
  | { kind: 'list'; person: Person; which: List }
  | { kind: 'card'; name: string; person?: Partial<Person> }
  | { kind: 'rays' }
  | { kind: 'join' };
type Card = { profile: Profile; social: Social };
type ReplyState = { open: boolean; items: Post[]; busy?: boolean; error?: string; answer?: number; serial?: number };
type View = {
  query: Query; id?: number; posts: Post[]; more: boolean; scroll: number;
  /** The first page of For you and People only: the posts paid to stay on top. */
  spotlight?: Post[];
  /** For you only: when its first page was ranked, and how many rows came since. */
  at?: number; skip?: number;
  /** For you only: this visit's own number, so its order differs from the last one's. */
  mix?: number;
  profile?: Profile; social?: Social; about?: boolean; issue?: string; olderError?: string;
};
type Actions = {
  message: (target: MessageTarget) => void; explorer: (address: string) => void; tip?: Tip;
  /** A validator on the Staking page, where the wallet has one. */
  validator?: (address: string) => void;
};
const newView = (query: Query, id?: number): View => ({ query, id, posts: [], more: false, scroll: 0 });
/** What the feed showed when Community was left: its first posts and the side panel. */
export type FeedShown = Pick<FeedState, 'tags' | 'people' | 'rays' | 'reactions' | 'max' | 'translating' | 'translations' | 'polls'>
  & { board: Board; view: View };
/** A first page or two. The rest is read again on the way down. */
const KEEP_POSTS = 40;
/** A first page asked for beside the board, for who seemed to be signed in. */
type Early = { viewer: number | null; mix?: number; page: Promise<Page | undefined> };
const currentTime = () => Math.floor(Date.now() / 1000);

// Scoped to one unlocked Workspace. Drafts never reach local storage or a
// different Network account. Opening an existing thread restores its draft.
export class FeedMemory {
  viewer?: number | null;
  gifs = new GifCache();
  filter: Filter = 'foryou';
  drafts: Record<string, Draft> = $state({});
  /** What the pages showed last. */
  readonly last?: LastShown;
  constructor(last?: LastShown) { this.last = last; }
  reset() {
    this.last?.drop();
    this.viewer = undefined;
    this.gifs = new GifCache();
    this.filter = 'foryou';
    this.drafts = {};
  }
}

export class FeedState {
  client: CommunityClient;
  actions: Actions;
  memory: FeedMemory;
  board = $state<Board>();
  tags = $state<Tag[]>([]);
  people = $state<Person[]>([]);
  rays = $state<Rays>();
  // The Rays shop, open over the feed until closed. A gift is bought for someone else;
  // `tab` is the one to open on, such as 'Send effects' from a chat's effect picker.
  shop = $state<Shop>();
  shopping = $state<{ gift?: Person; tab?: string } | null>(null);
  shopIssue = $state('');
  sound = $state(enabled());
  railIssue = $state('');
  reactions = $state(['⛏️', '🔥', '❤️', '👏', '😂']);
  max = $state(500);
  view = $state<View>(newView({ only: 'foryou' }));
  history: View[] = [];
  replies = $state<Record<number, ReplyState>>({});
  busy = $state(false);
  older = $state(false);
  pending = $state<Record<string, boolean>>({});
  issue = $state('');
  status = $state('');
  /** Rays that just came in, shown as the "+N Rays" pop-up. `at` restarts it. */
  earned = $state<{ rays: number; at: number }>();
  /** Words for messages made here, in the person's language (Community sets it). */
  // Set by the group chat: adds an @mention of this person to the message being written.
  mention?: (name: string) => void;
  say: Display['format'] = (key, ...values) => key.replace(/\{(\d+)\}/g, (_, i) => String(values[Number(i)] ?? ''));
  fresh = $state<Post[]>([]);
  now = $state(currentTime());
  explore = $state(false);
  expanded = $state(false);
  dialog = $state<Dialog>();
  scroller = $state<HTMLElement>();
  translating = $state(false);
  translations = $state<Record<number, string | null>>({});
  /** The answers of polls, by post. */
  polls = $state<Record<number, string[] | null>>({});
  originals = $state<Record<number, boolean>>({});
  private asking = new Asking();
  private translatingNow = false;
  private pictures = new Map<string, Promise<string>>();
  /** Small profile cards read lately (by lower-case name), shared by the hover card and
   *  the clicked card, so a face the mouse passed over opens at once. Kept for a minute. */
  private cards = new Map<string, { data: Promise<Card>; done?: Card }>();
  private boardRead?: Promise<unknown>;
  private revision = 0;
  private route = 0;
  private rail = 0;
  private polling = false;
  private preference = 0;
  private earning = 0;
  /** What shows is the last visit's, until this one's first answer. */
  private returning = false;
  /** The Rays on show are the last visit's: what came since isn't news. */
  private oldRays = false;
  private previewTries = 0;
  private feedback?: ReturnType<typeof setTimeout>;
  private previewTimer?: ReturnType<typeof setTimeout>;
  private disposed = false;
  /** Posts that were on screen: told to the Market in batches, each once. */
  private sawAlready = new Set<number>();
  private sawNow = new Set<number>();
  private sawTimer?: ReturnType<typeof setTimeout>;
  private lang: string;
  get you() { return this.board?.you; }
  /** The spotlight posts still on top (For you and People only). */
  get spotlit() { return lit(this.view.spotlight, this.now); }
  /** The feed, less what the spotlight already shows above it. */
  get posts() { return unlit(this.view.posts.filter(visible), this.spotlit); }
  get nested() { return !!(this.shopping || this.view.id || this.view.query.about || this.view.query.tag); }

  constructor(client: CommunityClient, memory: FeedMemory, actions: Actions, lang: string) {
    this.client = client;
    this.memory = memory;
    this.actions = actions;
    this.lang = lang;
  }

  private clear() {
    ++this.revision;
    ++this.route;
    ++this.rail;
    clearTimeout(this.previewTimer);
    clearTimeout(this.feedback);
    this.pictures.clear();
    this.cards.clear();
    this.board = this.rays = this.dialog = this.shop = undefined;
    this.shopping = null;
    this.history = [];
    this.view = newView({ only: 'foryou' });
    this.replies = {};
    this.translations = {};
    this.polls = {};
    this.originals = {};
    ++this.preference;
    ++this.earning;
    this.translating = false;
    this.asking.clear();
    this.pending = {};
    this.tags = []; this.people = []; this.fresh = [];
    this.busy = this.older = this.explore = false;
    this.status = this.railIssue = '';
    clearTimeout(this.sawTimer);
    this.sawTimer = undefined;
    this.sawAlready.clear();
    this.sawNow.clear();
    this.memory.reset();
  }

  /** What a later visit draws before its first answer; nothing while the feed itself has none. */
  shown(): FeedShown | undefined {
    const home = this.history[0] ?? this.view;
    const { board, tags, people, rays, reactions, max, translating } = this;
    if (!board || home.id || home.query.about || home.query.tag || home.query.only !== this.memory.filter || !home.posts.length) return;
    const posts = home.posts.slice(0, KEEP_POSTS), all = [...posts, ...home.spotlight ?? []];
    const ids = new Set(all.flatMap(p => [p.id, p.quote && !p.quote.gone ? p.quote.id : p.id]));
    const about = <T>(rows: Record<number, T>) => Object.fromEntries(Object.entries(rows).filter(([id]) => ids.has(Number(id))));
    const cut = posts.length < home.posts.length;
    return $state.snapshot({
      board, tags, people, rays, reactions, max, translating, translations: about(this.translations), polls: about(this.polls),
      view: { ...newView({ only: home.query.only }), posts, spotlight: home.spotlight, more: home.more || cut, at: home.at, mix: home.mix,
        skip: cut && home.skip != null ? posts.length : home.skip },
    }) as FeedShown;
  }

  /** Draws the last visit's feed. `refresh` then reads it again. */
  restore(shown: FeedShown) {
    Object.assign(this, shown);
    this.returning = true;
    this.oldRays = !!shown.rays;
    this.now = currentTime();
    superSource(this.you?.id ?? null, () => this.call({ kind: 'rays' }));
  }

  dispose() {
    void this.tellSeen();
    this.disposed = true;
    this.memory.gifs.leaveView();
    ++this.revision;
    ++this.route;
    ++this.rail;
    clearTimeout(this.previewTimer);
    clearTimeout(this.feedback);
    this.pictures.clear();
  }

  async call<R extends CommunityRequest>(request: R): Promise<Results[R['kind']]> {
    if (this.disposed || (!this.board && request.kind !== 'board')) throw 'locked';
    const version = this.revision;
    try {
      const viewer = this.you?.id ?? null;
      const route = this.route;
      const result = await this.client.request(viewer, request).catch(async error => {
        // A tab switch can land in the previous screen's rate-limit window.
        // Only retry reads needed to display this same page, once.
        if (error !== 'slow-down' || !['board', 'feed', 'thread'].includes(request.kind)) throw error;
        await new Promise(resolve => setTimeout(resolve, 1500));
        if (this.disposed || version !== this.revision || viewer !== (this.you?.id ?? null)) throw 'locked';
        if (route !== this.route) throw error;
        return this.client.request(viewer, request);
      });
      if (version !== this.revision) throw 'locked';
      // Your own look is always known, also where the answer names only the shop.
      const you = this.board?.you;
      if (you && result && typeof result === 'object' && 'worn' in result) remember({ id: you.id, name: you.name, look: (result as unknown as Shop).worn });
      return result;
    } catch (e) {
      if (version === this.revision && (e === 'signed-out' || e === 'account-changed' || e === 'locked')) {
        this.clear();
        this.issue = problem('account-changed');
      }
      throw e;
    }
  }

  /** Outside the Community page (the chats) the feed has no board yet; read it once, early. */
  ready(): Promise<unknown> {
    if (this.board) return Promise.resolve();
    this.boardRead ??= this.client.request(null, { kind: 'board' }).then(b => {
      if (!b || !('you' in b)) throw 'unavailable';
      this.board ??= b;
    });
    this.boardRead.catch(() => this.boardRead = undefined);
    return this.boardRead;
  }

  /** A person's profile and counts for the small card, read once a minute at most. */
  card(name: string, id?: number): Promise<Card> {
    const key = name.toLowerCase();
    const old = this.cards.get(key);
    if (old) return old.data;
    const entry = {} as { data: Promise<Card>; done?: Card };
    entry.data = (async () => {
      await this.ready();
      // When the face already carries the account id, read counts alongside the profile.
      const early = id ? this.call({ kind: 'social', id }) : undefined;
      early?.catch(() => {});
      const profile = await this.call({ kind: 'profile', name });
      const social = early && profile.account.id === id ? await early : await this.call({ kind: 'social', id: profile.account.id });
      return entry.done = { profile, social };
    })();
    entry.data.catch(() => { if (this.cards.get(key) === entry) this.cards.delete(key); });
    this.cards.set(key, entry);
    setTimeout(() => { if (this.cards.get(key) === entry) this.cards.delete(key); }, 60_000);
    return entry.data;
  }
  /** The card already read, if any, without waiting. */
  cardNow(name: string): Card | undefined { return this.cards.get(name.toLowerCase())?.done; }
  /** Forget a card that changed (a follow), so the next one reads it fresh. */
  forgetCard(name: string) { this.cards.delete(name.toLowerCase()); }

  /** Whom an @ in the composer offers at once: in a reply, whoever it answers (`to`), the
   *  post's author and the others who replied, the latest first; then those on screen. */
  near(parent?: number, to?: number): Person[] {
    const posts = [...this.spotlit, ...this.posts];
    const replies = parent ? this.replies[parent]?.items.filter(visible) ?? [] : [];
    return [replies.find(r => r.id === to), posts.find(p => p.id === parent), ...[...replies].reverse(), ...posts]
      .flatMap(p => p?.author?.name ? [p.author] : []);
  }
  /** Someone a post names, from their name alone: as they're shown on screen, if they are. */
  known(name: string): Named {
    const find = name.toLowerCase();
    const seen = [...(this.you ? [this.you] : []), ...this.near(), ...Object.values(this.replies).flatMap(r => r.items.flatMap(p => p.author ?? []))];
    return seen.find(p => p.name?.toLowerCase() === find) ?? { name };
  }

  picture = (name: string): Promise<string> => {
    const old = this.memory.gifs.cachedImage(name) ?? this.pictures.get(name);
    if (old) return old;
    if (this.disposed) return Promise.reject();
    const data = this.client.picture(name);
    if (this.pictures.size >= 48) this.pictures.delete(this.pictures.keys().next().value!);
    this.pictures.set(name, data);
    void data.catch(() => this.pictures.delete(name));
    return data;
  };

  toast(text: string) {
    clearTimeout(this.feedback);
    this.status = text;
    this.feedback = setTimeout(() => this.status = '', 3200);
  }

  async run(key: string, task: () => Promise<void>) {
    if (this.pending[key] || this.disposed) return;
    const version = this.revision;
    this.issue = '';
    this.pending[key] = true;
    try { await task(); }
    catch (e) { if (version === this.revision) this.issue = problem(e); }
    finally { if (version === this.revision) delete this.pending[key]; }
  }

  async refresh(initialPost?: number) {
    if (this.busy || this.older || this.disposed) return;
    this.busy = true;
    this.issue = '';
    const version = this.revision;
    // Asked before the wait: a face under the mouse reads the board too (ready), and may be first.
    const first = !this.board;
    // The posts of the last visit may be under someone's eyes by the time this one's come.
    const back = this.returning;
    this.returning = false;
    const start = () => {
      if (!this.board) this.view = newView({ only: this.memory.filter });
      if (initialPost) {
        this.history = [this.view];
        this.view = newView({ only: 'people' }, initialPost);
      }
    };
    if (first || back) start();
    const view = this.view;
    const early = this.early(view);
    try {
      const board = await this.call({ kind: 'board' });
      if (!board || !('you' in board)) throw 'unavailable';
      const viewer = board.you?.id ?? null;
      if (this.memory.viewer !== undefined && this.memory.viewer !== viewer) this.clear();
      // A profile asked for from another page meanwhile is open (and loading) already: keep it.
      const kept = (first || back) && !!this.board && view !== this.view;
      if (!this.board && view !== this.view) start();
      this.memory.viewer = viewer;
      this.board = board;
      // The Super switch reads your Rays (or Free) from here when it first opens.
      superSource(viewer, () => this.call({ kind: 'rays' }));
      // Let the requested posts get through before starting the sidebar reads.
      if (!kept && (view === this.view || !this.view.posts.length)) {
        await this.load(false, view === this.view && early?.viewer === viewer ? early : undefined, back);
      }
      if (this.disposed || !this.board || this.board.you?.id !== board.you?.id) return;
      void this.loadRail();
      void this.translationSetting();
    } catch (e) {
      if (version === this.revision) this.issue = problem(e);
    } finally {
      if (view === this.view || !this.board) this.busy = false;
    }
  }

  /** What the feed's next page is asked with. */
  private ask(v: View, more = false, mix = v.mix) {
    const last = v.posts[v.posts.length - 1];
    return v.query.only === 'foryou'
      ? { kind: 'feed' as const, ...v.query, at: more ? v.at : undefined, mix, skip: more ? v.skip ?? v.posts.length : undefined }
      : { kind: 'feed' as const, ...v.query, before: more && last ? cursor(last) : undefined };
  }
  private newMix = (v: View) => v.query.only === 'foryou' ? Math.floor(Math.random() * 2 ** 32) : undefined;

  /** The first page, asked for beside the board where it's known who is
   *  signed in. The Market refuses it, and `refresh` leaves it unused, if
   *  the board then says it's someone else. */
  private early(v: View): Early | undefined {
    const viewer = this.board ? this.you?.id ?? null : this.memory.last?.now().account;
    if (viewer === undefined || v.id || v.query.about) return;
    const mix = this.newMix(v), request = this.ask(v, false, mix);
    const page = this.toldSeen().then(() => this.disposed ? undefined : this.client.request(viewer, request)).catch(() => undefined);
    return { viewer, mix, page };
  }

  async loadRail(updateBoard = false) {
    const token = ++this.rail;
    this.railIssue = '';
    const collect = async (task: Promise<void>) => {
      try { await task; }
      catch (e) { if (token === this.rail) this.railIssue = problem(e); }
    };
    if (updateBoard) void collect(this.call({ kind: 'board' }).then(b => {
      if (token !== this.rail) return;
      if (b.you?.id !== this.you?.id) { this.clear(); this.issue = problem('account-changed'); }
      else this.board = b;
    }));
    void collect(this.call({ kind: 'tags' }).then(r => { if (token === this.rail) this.tags = r.tags; }));
    void collect(this.call({ kind: 'suggested' }).then(r => { if (token === this.rail) this.people = r.people; }));
    if (this.you) void this.updateRays();
  }

  async updateRays() {
    if (!this.you) return;
    const serial = ++this.earning;
    try {
      const next = await this.call({ kind: 'rays' });
      if (serial !== this.earning) return;
      const previous = this.oldRays ? undefined : this.rays;
      this.oldRays = false;
      this.rays = next;
      learnRays(next);
      if (!next.active) return;
      const reward = rewards(previous, next, this.say);
      if (!reward) return;
      if (reward.rays) this.earned = { rays: reward.rays, at: Date.now() };
      else this.toast(reward.text);
      chime(this.sound);
    } catch { /* Rewards are optional when the network is unavailable. */ }
  }

  openShop(gift?: Person, tab?: string) {
    if (!this.verify()) return;
    this.dialog = undefined;
    this.explore = false;
    this.shopping = { gift, tab };
    void this.loadShop();
  }

  async loadShop() {
    this.shopIssue = '';
    try {
      // Outside the Community page (the chats' sticker picker, an Orien's wardrobe) the feed may have no board yet.
      if (!this.board) {
        const board = await this.call({ kind: 'board' });
        if (!board || !('you' in board)) throw 'unavailable';
        this.board ??= board;
      }
      this.shop = await this.call({ kind: 'shop' });
    }
    catch (e) {
      // A server without the shop yet answers not-found.
      this.shopIssue = e === 'not-found' ? 'The shop isn’t open on Orien Network yet. Try again in a moment.' : problem(e);
    }
  }

  /** Buys each item, for you (each is worn as it is bought) or as gifts.
   *  `sent` hears of each one done, so a stop partway leaves only the rest
   *  to try again. */
  async buy(ids: string[], to?: Person, sent?: (id: string) => void) {
    let done = 0;
    await this.run('shop', async () => {
      for (const item of ids) {
        this.shop = await this.call({ kind: 'buy', item, to: to?.id });
        done++;
        sent?.(item);
      }
    });
    if (done) {
      if (!to) this.restyle(this.shop?.worn ?? null);
      void this.updateRays();
    }
    return done === ids.length;
  }

  /** Puts on (or with null, takes off) items already owned. */
  async wear(changes: [Slot, string | null][]) {
    let done = 0;
    await this.run('shop', async () => {
      for (const [slot, item] of changes) {
        this.shop = await this.call({ kind: 'wear', slot, item });
        done++;
      }
    });
    if (done) this.restyle(this.shop?.worn ?? null);
    return done === changes.length;
  }

  // Your new look shows at once on what is already loaded.
  private restyle(look: Look | null) {
    const id = this.you?.id;
    if (!id || !this.board?.you) return;
    this.board.you.look = look;
    remember({ id, name: this.board.you.name, look });
    const paint = (p?: Post | { gone: true } | null) => {
      if (!p || 'gone' in p && p.gone) return;
      const post = p as Post;
      for (const who of [post.author, post.reposted_by, post.subject]) if (who?.id === id) who.look = look;
      paint(post.quote);
    };
    for (const v of [this.view, ...this.history]) {
      v.posts.forEach(paint);
      v.spotlight?.forEach(paint);
      if (v.profile?.account.id === id) v.profile.account.look = look;
    }
    for (const thread of Object.values(this.replies)) thread.items.forEach(paint);
  }

  async translationSetting() {
    const serial = ++this.preference;
    let on = true;
    try { on = localStorage.getItem('translate') !== 'off'; } catch { /* Private browsing */ }
    if (this.you) {
      try { on = (await this.call({ kind: 'preference' })).on; } catch { /* Keep the local preference. */ }
    }
    if (serial !== this.preference) return;
    this.translating = on;
    void this.translate();
  }

  toggleTranslation() {
    void this.run('translate', async () => {
      ++this.preference;
      const on = !this.translating;
      if (this.you) await this.call({ kind: 'set_translation', on });
      this.translating = on;
      try { localStorage.setItem('translate', on ? 'on' : 'off'); } catch { /* Optional */ }
      if (on) void this.translate();
    });
  }

  async translate() {
    if (!this.translating || this.translatingNow || this.disposed || !this.board) return;
    const ids = new Set<number>();
    const polls = new Set<number>();
    for (const p of [...this.spotlit, ...this.posts]) {
      const thread = this.replies[p.id];
      for (const row of [p, thread?.open ? thread.items : []].flat()) {
        if (row.kind === 'post' && row.body && !this.spoken(row)) ids.add(row.id);
        if (row.kind === 'post' && row.poll) polls.add(row.id);
        if (row.quote && !row.quote.gone && row.quote.body && !this.spoken(row.quote)) ids.add(row.quote.id);
      }
    }
    const missing = (id: number) => (ids.has(id) && !(id in this.translations)) || (polls.has(id) && !(id in this.polls));
    const batch = [...new Set([...ids, ...polls])].filter(id => missing(id) && this.asking.due(String(id))).slice(0, 40);
    if (!batch.length) return;
    this.translatingNow = true;
    const keys = batch.map((id): [string, number] => [String(id), id]);
    this.asking.sent(batch.map(String));
    try {
      const answer = await this.call({ kind: 'translate', lang: this.lang, ids: batch });
      Object.assign(this.translations, answer.translations);
      // A Market without them is not asked again.
      Object.assign(this.polls, answer.polls ?? Object.fromEntries(batch.filter(id => polls.has(id)).map(id => [id, null])));
    } catch { /* Always keep the original text readable. */ }
    finally { this.translatingNow = false; }
    // What got no answer is asked for again in a while.
    this.asking.answered(keys, Object.fromEntries(batch.filter(id => !missing(id)).map(id => [id, null])));
    const wait = this.asking.wait(batch.map(String));
    if (wait !== undefined) setTimeout(() => void this.translate(), wait);
    void this.translate();
  }

  /** A meme of ready captions only: this app has them in every language itself. */
  private spoken = (p: Post) => drawable(p.meme) && !typed(p.meme, this.lang);

  text(p: Post) {
    return (this.translating && !this.originals[p.id] && this.translations[p.id]) || p.body;
  }

  /** Whether the post's words, or its poll's answers, can be read in the person's language. */
  translated(p: Post) {
    return this.translating && !!(this.translations[p.id] || this.polls[p.id]);
  }

  /** What a poll's answer `i` says. Votes go by its place, so its words can change. */
  answer(p: Post, i: number) {
    return (this.translating && !this.originals[p.id] && this.polls[p.id]?.[i]) || p.poll!.options[i]!.text;
  }

  private accept(page: Page, more: boolean) {
    this.now = currentTime();
    const { only, tag, about } = this.view.query;
    const data = append(more ? this.view.posts : [], page, only === 'foryou' ? p => p.id : cursor);
    Object.assign(this.view, data);
    if (only === 'foryou') this.view.skip = (more ? this.view.skip ?? 0 : 0) + page.posts.length;
    if (!more) this.view.spotlight = (only === 'people' || only === 'foryou') && !tag && !about && Array.isArray(page.spotlight) ? page.spotlight : undefined;
    if (page.reactions?.length) this.reactions = page.reactions;
    if (page.max) this.max = page.max;
    if (!more) {
      this.fresh = [];
      this.previewTries = 0;
      for (const p of [...this.spotlit, ...this.posts]) if (this.replies[p.id]?.open) void this.thread(p.id);
    }
    this.previews();
    void this.translate();
  }

  /** A post was on screen long enough to be read (Post.svelte). */
  saw(p: Post) {
    if (!this.you || p.kind !== 'post' || p.parent || this.sawAlready.has(p.id)) return;
    this.sawAlready.add(p.id);
    this.sawNow.add(p.id);
    this.sawTimer ??= setTimeout(() => void this.tellSeen(), 4000);
  }
  /** Tells the Market what was on screen. Never in the way: a failed report
   *  only means those posts may come first again. */
  private async tellSeen() {
    clearTimeout(this.sawTimer);
    this.sawTimer = undefined;
    const ids = [...this.sawNow].slice(0, 200);
    this.sawNow.clear();
    if (!ids.length || !this.you || this.disposed) return;
    await this.client.request(this.you.id, { kind: 'saw', ids }).catch(() => {});
  }

  /** A new visit starts with what hasn't been seen, so that goes first, unless it's slow. */
  private toldSeen = () => Promise.race([this.tellSeen(), new Promise<void>(resolve => setTimeout(resolve, 1500))]);

  /** Whether someone is past the top of the feed, or in the middle of something there. */
  private reading() {
    return (this.scroller?.scrollTop ?? 0) > 0 || !!this.dialog || Object.values(this.replies).some(r => r.open);
  }
  /** Newer posts wait behind a button, and what's being read stays where it is. */
  private offer(page: Page) {
    this.fresh = this.view.query.only === 'foryou'
      ? unseenPosts([...this.spotlit, ...this.view.posts], page, this.view.at) : freshPosts(this.view.posts, page);
  }

  /** `early`: the first page, already asked for. `back`: what shows is the last visit's. */
  async load(more = false, early?: Early, back = false) {
    const v = this.view;
    if (more && (!v.more || this.busy || this.older || v.id)) return;
    const serial = ++this.route;
    this.busy = !more;
    this.older = more;
    v.issue = v.olderError = '';
    try {
      if (v.id) {
        const result = await this.call({ kind: 'thread', id: v.id });
        if (serial !== this.route) return;
        if (!result.post || !visible(result.post)) { v.posts = []; throw 'not-found'; }
        v.posts = [result.post];
        const answer = this.replies[result.post.id]?.answer;
        this.replies[result.post.id] = { open: true, items: result.replies, answer: result.replies.some(r => r.id === answer) ? answer : undefined };
        void this.translate();
      } else {
        if (v.query.about && !more) void this.loadProfile(v, v.query.about);
        // For you is ranked at one moment, `at`, kept for its later pages so the order holds.
        // A new visit starts with what hasn't been seen, in a new mix.
        let { at, mix } = v;
        let page = await early?.page;
        if (serial !== this.route) return;
        if (page) { mix = early!.mix; at = undefined; }
        else {
          if (v.query.only === 'foryou' && (!more || !v.at)) {
            at = undefined;
            mix = this.newMix(v);
            await this.toldSeen();
            if (serial !== this.route) return;
          }
          page = await this.call(this.ask({ ...v, at }, more, mix));
        }
        // A Market from before For you sends every post, the network's too:
        // People's order then, still without network posts.
        if (v.query.only === 'foryou' && !page.ranked) {
          const last = v.posts[v.posts.length - 1];
          page = await this.call({ kind: 'feed', ...v.query, only: 'people', before: more && last ? cursor(last) : undefined });
          at = undefined;
        } else if (v.query.only === 'foryou') at ??= page.at ?? currentTime();
        if (v.query.only === 'foryou') page = peopleOnly(page);
        if (serial === this.route && back && v.posts.length && this.reading()) { this.offer(page); return; }
        if (serial === this.route) Object.assign(v, { at, mix });
        if (serial === this.route) this.accept(page, more);
      }
    } catch (e) {
      if (serial === this.route) {
        if (more) v.olderError = problem(e);
        else v.issue = problem(e);
      }
    } finally {
      if (serial === this.route) this.busy = this.older = false;
    }
  }

  private async loadProfile(view: View, name: string) {
    try {
      const profile = await this.call({ kind: 'profile', name });
      if (view !== this.view) return;
      view.profile = profile;
      view.social = await this.call({ kind: 'social', id: profile.account.id });
    } catch (e) {
      if (view === this.view) view.issue = problem(e);
    }
  }

  // Late link cards patch only their own rows, leaving scroll, drafts and
  // older pages intact. New posts wait behind the reader's explicit choice.
  private previews() {
    clearTimeout(this.previewTimer);
    const waiting = this.posts.slice(0, 20).filter(p => !p.link && /https?:\/\//.test(p.body) &&
      !video(p.body) && currentTime() - p.created < 180);
    const view = this.view;
    if (!waiting.length || ++this.previewTries > 15 || this.disposed) return;
    this.previewTimer = setTimeout(async () => {
      if (view !== this.view || document.hidden) return;
      try {
        const page = await this.call({ kind: 'feed', ...view.query, at: view.at, mix: view.mix });
        if (view !== this.view) return;
        for (const p of waiting) p.link = page.posts.find(row => row.id === p.id)?.link;
      } catch { /* Retry only the public preview read. */ }
      this.previews();
    }, 3000);
  }

  async poll() {
    this.now = currentTime();
    if (this.disposed || document.hidden || !document.hasFocus() || this.busy || this.older || this.polling || !this.board) return;
    this.polling = true;
    const serial = this.route;
    if (this.you) void this.updateRays();
    try {
      if (this.view.id || this.view.query.about || this.explore) return;
      const { query } = this.view;
      // For you's order is ranked: never reshuffle it here, only offer a newer first page.
      let page = await this.call({ kind: 'feed', ...query, ...query.only === 'foryou' ? { mix: this.view.mix } : {} });
      if (query.only === 'foryou') page = peopleOnly(page);
      if (serial === this.route) this.offer(page);
    } catch { /* Keep a readable feed on a failed background refresh. */ }
    finally { this.polling = false; }
  }

  top() {
    if (this.scroller) this.scroller.scrollTop = 0;
  }

  private visit(view: View, save = true) {
    this.dialog = undefined;
    this.shopping = null;
    this.explore = false;
    if (save) {
      this.view.scroll = this.scroller?.scrollTop ?? 0;
      this.history = [...this.history.slice(-9), this.view];
    }
    this.view = view;
    this.fresh = [];
    this.issue = '';
    this.top();
    void this.load();
  }

  profile(name: string) { this.visit(newView({ only: 'people', about: name })); }
  tag(tag: string) { this.visit(newView({ only: 'people', tag })); }
  post(id: number) { this.visit(newView({ only: 'people' }, id)); }

  filter(only: Filter) {
    const { query, profile, social } = this.view;
    if (!query.about && !query.tag) this.memory.filter = only;
    this.visit({ ...newView({ ...query, only }), profile, social }, false);
  }

  home() {
    this.history = [];
    this.visit(newView({ only: this.memory.filter }), false);
  }

  back() {
    if (this.dialog) { this.dialog = undefined; return true; }
    if (this.explore) { this.explore = false; return true; }
    if (this.shopping) { this.shopping = null; return true; }
    const view = this.history.pop();
    if (!view) return false;
    ++this.route;
    this.busy = this.older = false;
    this.view = view;
    this.fresh = [];
    this.issue = '';
    if ((!view.posts.length || (view.query.about && !view.profile)) && !view.issue) void this.load();
    else this.previews();
    void tick().then(() => { if (this.scroller) this.scroller.scrollTop = view.scroll; });
    return true;
  }

  async thread(id: number) {
    this.replies[id] ??= { items: [], open: false };
    const row = this.replies[id]!;
    const serial = row.serial = (row.serial || 0) + 1;
    row.busy = true;
    row.error = '';
    try {
      const result = await this.call({ kind: 'thread', id });
      if (row !== this.replies[id] || row.serial !== serial) return;
      if (!result.post) throw 'not-found';
      this.patch(id, result.post);
      row.items = result.replies;
      if (!row.items.some(r => r.id === row.answer)) row.answer = undefined;
      void this.translate();
    } catch (e) { if (row.serial === serial) row.error = problem(e); }
    finally { if (row.serial === serial) row.busy = false; }
  }

  toggleReplies(post: Post) {
    if (this.view.id) return;
    this.replies[post.id] ??= { open: false, items: [] };
    const row = this.replies[post.id]!;
    row.open = !row.open;
    if (row.open && (post.replies || row.error)) void this.thread(post.id);
  }

  patch(id: number, changes: Partial<Post>) {
    for (const view of [this.view, ...this.history]) {
      for (const p of [...view.posts, ...view.spotlight ?? []]) {
        if (p.id === id) {
          const feed_id = p.feed_id;
          Object.assign(p, changes);
          p.feed_id = feed_id;
        }
        if (p.quote && !p.quote.gone && p.quote.id === id) Object.assign(p.quote, changes);
      }
    }
    for (const row of Object.values(this.replies)) {
      for (const p of row.items) if (p.id === id) Object.assign(p, changes);
    }
  }

  verify(required = true) {
    if (this.you && (!required || this.you.verified)) return true;
    this.dialog = { kind: 'join' };
    return false;
  }

  follow(p: Person, on: boolean, card?: Social) {
    if (!this.verify(false)) return;
    void this.run('follow' + p.id, async () => {
      const social = await this.call({ kind: 'follow', id: p.id, on });
      p.you_follow = social.you_follow;
      if (card) Object.assign(card, social);
      this.forgetCard(p.name);
      for (const v of [this.view, ...this.history]) if (v.profile?.account.id === p.id) v.social = social;
      void this.loadRail(true);
      if (this.view.query.only === 'following') void this.load();
    });
  }

  /** `boost`: a super reaction, paid in Rays, with a burst everyone sees. */
  react(p: Post, emoji: string, boost = false) {
    if (!this.verify()) return;
    this.dialog = undefined;
    // Your own super reaction stays: picking it again plays its burst instead.
    if (p.reactions?.some(r => r.emoji === emoji && r.super_me)) { this.replay(p.id, emoji); return; }
    if (boost) { this.superReact(p, emoji); return; }
    void this.run('react' + p.id, async () => {
      const { on } = await this.call({ kind: 'react', id: p.id, emoji });
      const reactions = [...(p.reactions ?? [])];
      const old = reactions.find(r => r.emoji === emoji);
      if (!old && on) reactions.push({ emoji, count: 1, me: true, names: [this.you!.name] });
      else if (old && old.me !== on) { old.me = on; old.count += on ? 1 : -1; }
      this.patch(p.id, { reactions: reactions.filter(r => r.count) });
      await this.thread(p.parent || p.id);
      void this.updateRays();
    });
  }

  /** Plays the burst of a post's reaction chip again, where it shows. */
  replay(id: number, emoji: string) {
    const chip = (this.scroller ?? document).querySelector('[data-post-chip="' + id + '"][data-zoom-emoji="' + CSS.escape(emoji) + '"]');
    if (chip) superBurst(chip);
  }

  // Shown (and bursting) at once; taken back if the Market refuses it.
  private superReact(p: Post, emoji: string) {
    if (this.pending['react' + p.id] || this.disposed) return;
    const version = this.revision;
    const before = p.reactions ?? [];
    const undo = superSending('post', p.id, emoji);
    this.issue = '';
    this.pending['react' + p.id] = true;
    this.patch(p.id, { reactions: boosted(before, emoji, this.you?.name) as Post['reactions'] });
    void (async () => {
      try {
        const answer = await this.call({ kind: 'react', id: p.id, emoji, super: true });
        if (typeof answer.balance === 'number') {
          learnRays({ balance: answer.balance });
          if (this.rays) this.rays.balance = answer.balance;
        }
        await this.thread(p.parent || p.id).catch(() => {});
        void this.updateRays();
      } catch (e) {
        if (version !== this.revision) return;
        undo();
        this.patch(p.id, { reactions: before });
        this.issue = superProblem(e, this.say) ?? problem(e);
      } finally {
        if (version === this.revision) delete this.pending['react' + p.id];
      }
    })();
  }

  draft(key: string) {
    this.memory.drafts[key] ??= { body: '', photos: [] };
    return this.memory.drafts[key]!;
  }

  quote(post: Post) {
    this.draft('main').quote = post;
    this.memory.filter = 'people';
    this.home();
    void tick().then(() => this.scroller?.querySelector<HTMLTextAreaElement>('textarea')?.focus());
  }

  /** Posts a meme. Its words go as words, so everyone reads them in their own language. */
  async postMeme(meme: NewMeme) {
    if (!this.verify()) return;
    const receipt = await this.call({ kind: 'publish', post: { body: '', meme } });
    if (!receipt.id) throw 'unconfirmed';
    this.dialog = undefined;
    this.memory.filter = 'people';
    this.home();
    this.toast(receipt.consolidate ? postingTip : 'Posted. Everyone reads it in their own language.');
    void this.loadRail(true);
  }

  async submit(key: string, parent?: number, reply_to?: number) {
    const draft = this.draft(key);
    if (!this.verify() || !ready(draft, this.max)) return;
    draft.sending = true;
    draft.error = '';
    const post: NewPost = { body: draft.body.trim(), parent, reply_to, quote: draft.quote?.id, gif: draft.gif };
    try {
      if (draft.poll) post.poll = { hours: draft.poll.hours, options: draft.poll.options.map(o => o.trim()).filter(Boolean) };
      if (draft.photos.length) {
        post.pictures = [];
        for (const photo of draft.photos) {
          photo.name ??= (await this.call({ kind: 'upload', data: photo.data })).name;
          if (!photo.name) throw 'unconfirmed';
          post.pictures.push(photo.name);
        }
      }
      const receipt = await this.call({ kind: 'publish', post });
      if (!receipt.id) throw 'unconfirmed';
      Object.assign(draft, { body: '', photos: [], quote: undefined, gif: undefined, poll: undefined });
      if (parent) {
        if (reply_to && this.replies[parent]) this.replies[parent].answer = undefined;
        await this.thread(parent);
      } else {
        this.memory.filter = 'people';
        this.home();
      }
      if (receipt.consolidate) this.toast(postingTip);
      void this.loadRail(true);
    } catch (e) { draft.error = problem(e); }
    finally { draft.sending = false; }
  }
}

export const [feed, setFeed] = createContext<FeedState>();
