<script lang="ts">
  import { portal } from '../../platform.ts';
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import Clapperboard from '@lucide/svelte/icons/clapperboard';
  import Upload from '@lucide/svelte/icons/upload';
  import Play from '@lucide/svelte/icons/play';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import Search from '@lucide/svelte/icons/search';
  import Trash from '@lucide/svelte/icons/trash-2';
  import Pencil from '@lucide/svelte/icons/pencil';
  import ImageUp from '@lucide/svelte/icons/image-up';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Share2 from '@lucide/svelte/icons/share-2';
  import ShareDialog from '../collectables/ShareDialog.svelte';
  import { sharing } from '../collectables/share.ts';
  import { age, duration, newest, oneVideo, playerOrigins, playerUrl, resume, videoLink, views, recommended } from './share.ts';
  import { words } from './words.svelte.ts';
  import Languages from '@lucide/svelte/icons/languages';
  import Expand from '@lucide/svelte/icons/maximize-2';
  import X from '@lucide/svelte/icons/x';
  import Creator from './Creator.svelte';
  import Maker from './Maker.svelte';
  import Report from './Report.svelte';
  import Review from './Review.svelte';
  import type { Decision, ReviewItem } from './review.ts';
  import Flag from '@lucide/svelte/icons/flag';
  import ShieldCheck from '@lucide/svelte/icons/shield-check';
  import Dialog from '../community/Dialog.svelte';
  import Modal from '../../components/Modal.svelte';
  import Toast from '../../components/Toast.svelte';
  import { FeedState, setFeed, type FeedMemory } from '../community/feed.svelte.ts';
  import type { Tip } from '../community/tips.ts';
  import type { CommunityClient, MessageTarget } from '../../services/community.ts';
  import { aiTrick, tricksAi } from '../../services/posting.ts';
  import { display, packs } from '../../preferences.svelte.ts';
  import Comments from './Comments.svelte';
  import Dropdown from '../../components/Dropdown.svelte';
  import { autoGrow } from '../../components/autoGrow.ts';
  import MembersOnly from '../../components/MembersOnly.svelte';
  import { direct } from '../orienverse/market.ts';
  import type { Ticket } from './upload.ts';
  import { uploads } from './uploads.svelte.ts';
  import { posterFrom } from './poster.ts';
  import { corners } from './corner.svelte.ts';

  type Video = {
    id: string; creator: string; title: string; created: number; poster: string | null;
    mine: boolean; state: 'ready' | 'processing' | 'failed' | 'held'; seconds: number | null;
    /** Only on the viewer's own videos. */
    description?: string | null;
    /** The language it's in: what was heard, or until then what they said. */
    language?: string | null;
    /** Still processing, but Bunny doesn't have the whole file yet. */
    waiting?: boolean;
    views?: number;
    /** The viewer's own, hidden by a moderator, and what they wrote. */
    takenDown?: boolean; held?: string | null;
  };
  type Edited = { id: string; title: string; description: string; poster: string | null };
  type Feed = { viewer: number; configured: boolean; canUpload: boolean; unlimited?: boolean; videos: Video[];
    /** How many wait for a decision: only for moderators. */
    reviews?: number | null;
    /** Whether older ones follow, and how many there are in all: only for one creator's list. */
    more?: boolean; total?: number | null };
  type Playback = { description?: string; library: number; token: string; expires: number; captions?: string | null };

  // The parent keys this page by account. Never reuse a feed, file or iframe between accounts.
  let { viewer, menu, banner, picture, signIn, start, leave, away = false, reopen, current = () => true, phone = false,
    community, memory, tip, message, profile, last }: {
    /** What this account's list showed last (`tube`): drawn at once while it's read again. */
    last?: { tube?: unknown };
    /** For creators' profiles: the same loader Community and Messages use. */
    community?: CommunityClient; memory?: FeedMemory; tip?: Tip;
    message?: (target: MessageTarget) => void; profile?: (name: string) => void;
    /** A video opened from a post or chat: it plays at once, and Back calls `leave`. */
    start?: string; leave?: () => void;
    /** Another page is showing: only the small player does. */
    away?: boolean; reopen?: () => void;
    /** On a phone the menu is Back itself, so the title stays put. */
    phone?: boolean;
    viewer?: number; menu: Snippet; banner?: Snippet<[boolean?, boolean?]>;
    picture?: (file: string) => Promise<string>; signIn?: () => void; current?: () => boolean;
  } = $props();

  const say = display();
  const { settings, t, tr, format } = say;
  const lang = $derived(settings.language);
  const spoken = Object.entries(packs).map(([value, pack]) => ({ value, label: pack.name, lang: value }));
  const titled = (video: Video) => words.title(lang, video);
  // The video whose own words are shown instead of their translation.
  let original = $state('');
  let switching = $state(false);
  async function toggleTranslation() {
    if (!viewer || switching) return;
    switching = true;
    try { await words.set(!words.on, viewer, community); }
    catch (e) { error = reason(e); }
    finally { switching = false; }
  }
  const people = untrack(() => community && memory
    ? setFeed(new FeedState(community, memory, { message: target => message?.(target), explorer: () => {}, tip }, settings.language)) : undefined);
  if (people) untrack(() => {
    people.profile = name => { people.dialog = undefined; profile?.(name); };
    people.say = format;
    if (picture) people.picture = picture;
  });

  let feed = $state.raw<Feed | undefined>(untrack(() => start ? undefined : last?.tube as Feed | undefined));
  let active = $state<{ video: Video; src: string; description: string; grant: { library: number; token: string; expires: number; captions?: string | null } }>();
  // The video plays on in a corner while the list or another page shows. Its frame never moves
  // in the document, only its style changes: a frame that moves starts over.
  let docked = $state(false);
  const mini = $derived(!!active && (docked || away));
  const shown = $derived(docked ? undefined : active);
  // Paused by the viewer, or over: nothing to keep playing.
  let stopped = $state(false);
  export const watching = () => !!active;
  const place = corners();
  let playerState = $state<'loading' | 'ready' | 'blocked' | 'slow'>('loading');
  let pending = $state('');
  let tab = $state<'latest' | 'following' | 'mine' | 'review'>('latest');
  const mine = $derived(tab === 'mine');
  // The creator whose page is open, and where Back goes: the video it was opened from, or the list.
  let creator = $state.raw<{ name: string; from?: Video; top: number; target: string; outside?: boolean }>();
  const scope = sharing();
  let shareOpen = $state(false);
  // The shared video this page was opened for, until it plays or turns out to be gone.
  let starting = $state(untrack(() => start));
  let query = $state('');
  let error = $state('');
  // The video its owner is asked about before it goes.
  let removing = $state.raw<Video>();
  let deleting = $state(false);
  let removeError = $state('');
  let uploading = $state(false);
  // What is being reported: the video on screen, or a comment under it.
  let reporting = $state.raw<{ id: string; about: string; comment?: number }>();
  const moderator = $derived(typeof feed?.reviews === 'number');
  let reviews = $state.raw<ReviewItem[]>();
  // The item asked about before it's hidden or deleted.
  let judging = $state.raw<{ item: ReviewItem; decision: Decision }>();
  let judgeReason = $state('');
  let judgeError = $state('');
  let deciding = $state(false);
  let file = $state.raw<File>();
  let source = $state('');
  let draft = $state(untrack(() => ({ title: '', description: '', language: settings.language })));
  let titleEdited = false;
  // The video being edited. `poster` is a new thumbnail (a JPEG data URL), if one was chosen.
  let editing = $state<{ video: Video; title: string; description: string; language: string; poster: string }>();
  let saving = $state(false);
  let editError = $state('');
  // Publish was pressed and Market is being asked for the permission to upload.
  let publishing = $state(false);
  let uploadError = $state('');
  let scroll: HTMLDivElement;
  let returnTop = 0;
  let returnTarget = '';
  let backButton = $state<HTMLButtonElement>();
  let live = true;
  let stamp = 0;
  let loading = $state(false);
  // One creator's whole list, those of everyone you follow, or your own. Except for Following,
  // the latest are in the feed already and show at once; the rest come from the Market, a page
  // at a time. Each list read is kept, so Back finds it as it was.
  let shelves = $state.raw<Record<string, { videos: Video[]; total: number; more: boolean }>>({});
  let filling = $state(false);
  let shelfStamp = 0;
  const key = $derived(creator ? 'by ' + creator.name : tab === 'latest' || tab === 'review' ? '' : tab);
  const listed = $derived(shelves[key]);
  $effect(() => { if (key) untrack(() => { if (feed) void fill(); }); });
  const videos = $derived((listed?.videos ?? (key === 'following' ? [] : feed?.videos) ?? []).filter(v => creator ? v.state === 'ready' && v.creator === creator.name : (mine ? v.mine : v.state === 'ready') &&
    (v.title + ' ' + titled(v) + ' ' + v.creator).toLowerCase().includes(query.trim().toLowerCase())));
  // What the column beside an open video offers.
  const beside = $derived(shown ? recommended(feed?.videos ?? [], shown.video) : []);
  // The big picture on top: any finished video, drawn anew each time the page opens.
  // It stays put while the list refreshes, unless that video is gone.
  let drawn = $state(untrack(() => anyReady(feed?.videos ?? [])));
  const featured = $derived(videos.find(v => v.id === drawn) ?? videos[0]);
  $effect(() => {
    if (!viewer || !words.on) return;
    words.want(viewer, lang, (shown ? [shown.video, ...beside] : videos).filter(v => v.state === 'ready'));
    if (active?.description) void words.wantDescription(viewer, lang, active.video.id, active.description);
  });

  async function call<T>(action: 'feed' | 'upload' | 'watch' | 'edit' | 'remove' | 'comments', body = {}): Promise<T> {
    if (!viewer || !live || !current()) throw Error(t('Sign in to Orien Network.'));
    const answer = await direct('POST', '/orientube/' + action, { viewer, ...body });
    if (!live || !current()) throw Error(t('The wallet account changed.'));
    return answer;
  }

  function reason(e: unknown) {
    if (String(e) === 'route not allowed') return t('This version of Orien Wallet can’t open OrienTube. Quit and reopen the updated app.');
    if (tricksAi(e)) return t(aiTrick);
    return e instanceof Error ? tr(e.message) : String(e) === 'unavailable' ? t('Open OrienTube inside Orien Wallet.') : tr(String(e));
  }

  /** Reads the open list again as far as it was read, or with `older` its next page. */
  async function fill(older = false) {
    const request = ++shelfStamp, list = key;
    if (!list) return;
    const pick = creator ? { creator: creator.name } : mine ? { mine: true } : { following: true };
    const before = listed?.videos ?? [];
    const found = older ? [...before] : [];
    const wanted = before.length + (older ? 1 : 0);
    filling = true;
    try {
      let answer: Feed;
      do {
        answer = await call<Feed>('feed', { ...pick, before: found.at(-1)?.id });
        if (request !== shelfStamp || list !== key) return;
        // A Market from before this existed answers with the feed: keep to what that holds.
        if (typeof answer.total !== 'number') {
          if (list === 'following') error = t('Following isn’t ready on Orien Network yet. Try again later.');
          return;
        }
        found.push(...answer.videos);
      } while (answer.more && answer.videos.length && found.length < wanted);
      shelves = { ...shelves, [list]: { videos: found, total: answer.total, more: !!answer.more } };
    } catch (e) { if (request === shelfStamp) error = reason(e); }
    finally { if (request === shelfStamp) filling = false; }
  }

  function anyReady(videos: Video[]) {
    const ready = videos.filter(v => v.state === 'ready');
    return ready[Math.floor(Math.random() * ready.length)]?.id ?? '';
  }
  async function refresh() {
    if (!viewer || !live) return;
    const request = ++stamp;
    loading = true;
    try {
      const result = await call<Feed>('feed');
      if (request !== stamp || result.viewer !== viewer) return;
      feed = result;
      if (last) last.tube = result;
      if (!result.videos.some(v => v.id === drawn && v.state === 'ready')) drawn = anyReady(result.videos);
      error = '';
      if (key) void fill();
      if (tab === 'review') void loadReviews();
      // A held video is in no list, but a moderator is looking at it.
      if (active?.video.state === 'held') return;
      const playing = active?.video.id;
      if (!playing || result.videos.some(v => v.id === playing && v.state === 'ready')) return;
      // Older than the feed, or gone. Only a clear answer stops a video that's playing.
      const still = result.videos.length >= newest && await oneVideo(viewer, playing, direct).catch(() => true);
      if (live && !still && active?.video.id === playing) active = undefined;
    } catch (e) {
      if (request === stamp) { feed = undefined; if (!mini) active = undefined; shelves = {}; error = reason(e); }
    } finally { if (request === stamp) loading = false; }
  }

  async function loadReviews() {
    try { reviews = (await call<{ items: ReviewItem[] }>('feed', { review: true })).items; }
    catch (e) { error = reason(e); }
  }

  /** Allowing is done at once: it can be taken down again. The rest is asked about first. */
  function judge(item: ReviewItem, decision: Decision) {
    judgeReason = judgeError = '';
    if (decision === 'keep') void settle(item, decision);
    else judging = { item, decision };
  }
  async function settle(item: ReviewItem, decision: Decision) {
    if (deciding) return;
    deciding = true;
    judgeError = '';
    try {
      await call('feed', { decide: { id: item.video.id, comment: item.comment?.id, decision, reason: judgeReason.trim() } });
      judging = undefined;
      // Watching it: it's gone, or on the page like any other now.
      if (!item.comment && active?.video.id === item.video.id) { const page = shown; active = undefined; if (page) restore(); }
      await Promise.all([loadReviews(), refresh()]);
    } catch (e) { if (judging) judgeError = reason(e); else error = reason(e); }
    finally { deciding = false; }
  }
  /** From the video's own page. */
  const takeDown = (video: Video) => judge({ video: { ...video, state: 'ready', mine: false }, held: null, takenDown: false, comment: null, reports: [] }, 'hide');

  async function playById(id: string) {
    await refresh();
    if (!live || !viewer) return;
    const video = feed?.videos.find(v => v.id === id && v.state === 'ready')
      ?? (feed && feed.videos.length >= newest ? await oneVideo<Video>(viewer, id).catch(() => undefined) : undefined);
    if (!live) return;
    if (video) return play(video);
    if (feed) error = t('This video isn’t available any more.');
  }

  /** Plays a video from the bell while this page is already open. */
  export async function watch(id: string) {
    if (uploading || editing) { people?.toast(t(uploading ? 'Finish or close your upload first.' : 'Finish editing your video first.')); return; }
    shareOpen = false;
    if (active?.video.id !== id) await playById(id);
    else expand();
  }

  function show(next: typeof tab) {
    tab = next;
    if (next === 'review') void loadReviews();
    removing = undefined;
    error = '';
  }

  let left = false;
  $effect(() => {
    const gone = away;
    untrack(() => {
      if (gone) {
        if (stopped) active = undefined;
        shareOpen = false;
        reporting = undefined;
        if (!deciding) judging = undefined;
        if (!deleting) removing = undefined;
        if (people) people.dialog = undefined;
      } else if (left) void refresh(); // What it lists may be old by now.
      left = gone;
    });
  });

  onMount(() => {
    if (viewer) void words.load(viewer, community);
    if (starting) void playById(starting).finally(() => starting = undefined);
    else void refresh();
    const timer = setInterval(() => {
      if (!document.hidden && !away && !loading && !editing && feed?.videos.some(v => v.state === 'processing')) void refresh();
    }, 12000);
    const visible = () => { if (!document.hidden && !away && !loading && !editing) void refresh(); };
    document.addEventListener('visibilitychange', visible);
    return () => {
      pop();
      live = false;
      clearInterval(timer);
      document.removeEventListener('visibilitychange', visible);
      if (source) URL.revokeObjectURL(source);
    };
  });

  function monitorPlayer(frame: HTMLIFrameElement) {
    const slow = setTimeout(() => {
      if (playerState === 'loading') playerState = 'slow';
    }, 12000);
    function ready(event: MessageEvent) {
      if (!playerOrigins.includes(event.origin) || event.source !== frame.contentWindow) return;
      let data = event.data;
      if (typeof data === 'string') {
        try { data = JSON.parse(data); } catch { return; }
      }
      if (data?.event === 'ready' || data?.method === 'ready') {
        playerState = 'ready';
        // Player.js, which Bunny speaks: it tells of these only if asked.
        for (const value of ['play', 'pause', 'ended', ...phone ? ['timeupdate'] : []]) {
          frame.contentWindow?.postMessage(JSON.stringify({ context: 'player.js', version: '0.0.11', method: 'addEventListener', value, listener: value }), event.origin);
        }
      } else if (data?.event === 'timeupdate') {
        if (Number.isFinite(data.value?.seconds)) reached = data.value.seconds;
        // Not before: Bunny first goes to where it last saw this video itself.
        if (resume.id && resume.id === active?.video.id) {
          frame.contentWindow?.postMessage(JSON.stringify({ context: 'player.js', version: '0.0.11', method: 'setCurrentTime', value: resume.at }), event.origin);
        }
        resume.id = '';
      }
      else if (data?.event === 'play') stopped = false;
      else if (data?.event === 'pause' || data?.event === 'ended') stopped = true;
    }
    function blocked(event: SecurityPolicyViolationEvent) {
      if (event.effectiveDirective === 'frame-src' && playerOrigins.some(origin => event.blockedURI.startsWith(origin))) {
        playerState = 'blocked';
      }
    }
    window.addEventListener('message', ready);
    document.addEventListener('securitypolicyviolation', blocked);
    return {
      destroy() {
        clearTimeout(slow);
        window.removeEventListener('message', ready);
        document.removeEventListener('securitypolicyviolation', blocked);
      },
    };
  }

  async function play(video: Video, feature = false) {
    if (pending || (video.state !== 'ready' && video.state !== 'held')) return;
    if (!shown) {
      returnTop = scroll.scrollTop;
      returnTarget = feature ? '.whole' : `[data-video="${CSS.escape(video.id)}"]`;
    }
    // It's playing in the corner already.
    if (docked && active?.video.id === video.id) return expand();
    pending = video.id;
    error = '';
    try {
      const { library, token, expires, captions, description = '' } = await call<Playback>('watch', { id: video.id, ...(words.on && { lang }) });
      if (pending !== video.id || uploading || !feed) return;
      if (!Number.isSafeInteger(library) || !/^[a-f0-9]{64}$/.test(token) || !Number.isSafeInteger(expires)) throw Error('Invalid playback permission.');
      playerState = 'loading';
      stopped = docked = false;
      original = '';
      reached = 0;
      active = { video, description, grant: { library, token, expires, captions }, src: playerUrl(library, video.id, token, expires, captions) };
      scroll.scrollTop = 0;
      await tick();
      if (live && active) backButton?.focus({ preventScroll: true });
    } catch (e) { error = reason(e); }
    finally { pending = ''; }
  }

  /** Leaves the video's page. It plays on in the corner, unless it's paused or over.
      Phones have no corner: an iPhone's own picture in picture takes over instead. */
  function dock() {
    pop();
    if (stopped || phone) active = undefined;
    else docked = true;
  }

  /** The playing video's page is closing: the phone's picture in picture takes it. An iPhone
      is told before the frame goes (Pip.m); Android opens a screen of its own (VideoActivity.kt). */
  function pop() {
    if (!phone || !shown || stopped || playerState !== 'ready') return;
    document.dispatchEvent(new CustomEvent('orien-video-leave'));
    const { library, token, expires, captions } = shown.grant;
    android()?.popVideo?.(playerUrl(library, shown.video.id, token, expires, captions, { protocol: 'https:', hostname: '' }), shown.video.id, reached);
  }

  /** From the corner back to the video's own page. */
  function expand() {
    if (!active || uploading || (editing && docked)) return;
    if (docked) {
      docked = false;
      scroll.scrollTop = 0;
    }
    if (away) reopen?.();
    void tick().then(() => { if (live && shown) backButton?.focus({ preventScroll: true }); });
  }

  // Android shrinks the whole app into its picture in picture: the page shows
  // nothing but the video then. iPhones do without the page (Pip.m).
  let pip = $state(false);
  type Android = { video?: (playing: boolean) => void; popVideo?: (url: string, id: string, at: number) => void };
  const android = () => phone ? (globalThis as { OrienAndroid?: Android }).OrienAndroid : undefined;
  /** Seconds into the playing video, for that hand-over. */
  let reached = 0;
  $effect(() => {
    if (!android()?.video) return;
    const small = (event: Event) => { pip = (event as CustomEvent<boolean>).detail; };
    window.addEventListener('orien-pip', small);
    return () => window.removeEventListener('orien-pip', small);
  });
  $effect(() => {
    const app = android();
    if (!app?.video) return;
    app.video(!!shown && playerState === 'ready' && !stopped);
    return () => app.video?.(false);
  });

  let player = $state<HTMLDivElement>();
  let drag = $state.raw<{ id: number; x: number; y: number; dx: number; dy: number; moving: boolean }>();
  function grab(event: PointerEvent) {
    if (event.button === 0) drag = { id: event.pointerId, x: event.clientX, y: event.clientY, dx: 0, dy: 0, moving: false };
  }
  function move(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.id) return;
    if (!event.buttons) { void drop(); return; }
    const dx = event.clientX - drag.x, dy = event.clientY - drag.y;
    if (!drag.moving) {
      if (Math.hypot(dx, dy) < 5) return;
      // Only now, so a plain click still reaches the button under it.
      player?.querySelector('.bar')?.setPointerCapture(event.pointerId);
    }
    drag = { ...drag, dx, dy, moving: true };
  }
  async function drop() {
    if (!drag) return;
    const moved = drag.moving;
    const page = player?.offsetParent?.getBoundingClientRect();
    if (!moved || !player || !page) { drag = undefined; return; }
    const from = player.getBoundingClientRect();
    place.right = from.left + from.width / 2 > page.left + page.width / 2;
    place.bottom = from.top + from.height / 2 > page.top + page.height / 2;
    drag = undefined;
    await tick();
    const to = player.getBoundingClientRect();
    if (!matchMedia('(prefers-reduced-motion: reduce)').matches) {
      player.animate([{ transform: `translate(${from.left - to.left}px, ${from.top - to.top}px)` }, { transform: 'none' }], { duration: 220, easing: 'cubic-bezier(.2,.8,.2,1)' });
    }
  }

  function openCreator(name: string, video: Video) {
    if (saving) return;
    pending = '';
    error = '';
    removing = undefined;
    // From one of their own videos, their page is already underneath.
    if (creator?.name === name) {
      if (shown) { dock(); restore(); }
      return;
    }
    creator = shown ? { name, from: shown.video, top: returnTop, target: returnTarget }
      : { name, top: scroll.scrollTop, target: `[data-creator="${CSS.escape(video.id)}"]` };
    if (shown) dock();
    scroll.scrollTop = 0;
    void tick().then(() => { if (live && creator) backButton?.focus({ preventScroll: true }); });
  }

  /** Someone's page, asked for from their profile: Back returns there. */
  export function visit(name: string) {
    if (saving || uploading || editing) return;
    pending = '';
    error = '';
    removing = undefined;
    if (shown) dock();
    creator = { name, top: 0, target: '', outside: true };
    scroll.scrollTop = 0;
    void tick().then(() => { if (live && creator) backButton?.focus({ preventScroll: true }); });
  }

  async function closeCreator() {
    const page = creator;
    if (!page) return;
    if (page.outside && leave) { pending = ''; creator = undefined; leave(); return; }
    // A video still opening from this page no longer should.
    pending = '';
    if (page.from) await play(page.from);
    if (!live || creator !== page) return;
    creator = undefined;
    returnTop = page.top;
    returnTarget = page.target;
    if (!shown) restore();
  }

  function askRemove(video: Video) {
    removeError = '';
    removing = video;
  }

  async function remove() {
    const id = removing?.id;
    if (!id || deleting) return;
    deleting = true;
    removeError = '';
    uploads.of(id)?.stop();
    try {
      await call('remove', { id });
      uploads.drop(id);
      const without = (list: Video[]) => list.filter(v => v.id !== id);
      if (feed) feed = { ...feed, videos: without(feed.videos) };
      shelves = Object.fromEntries(Object.entries(shelves).map(([k, s]) => {
        const videos = without(s.videos);
        return [k, { ...s, videos, total: s.total - (s.videos.length - videos.length) }];
      }));
      if (active?.video.id === id) { const page = shown; active = undefined; if (page) restore(); }
      removing = undefined;
      void refresh();
    } catch (e) { removeError = reason(e); }
    finally { deleting = false; }
  }

  // From My videos this takes the page. While watching it opens under the player, which keeps playing.
  async function edit(video: Video) {
    if (saving) return;
    removing = undefined;
    editError = '';
    if (!shown) {
      returnTop = scroll.scrollTop;
      returnTarget = `[data-video="${CSS.escape(video.id)}"]`;
    }
    editing = { video, title: video.title, description: video.description ?? '', language: video.language ?? '', poster: '' };
    if (shown) {
      await tick();
      scroll.querySelector('.studio')?.scrollIntoView({ block: 'nearest' });
      return;
    }
    scroll.scrollTop = 0;
    await tick();
    if (live && editing) backButton?.focus({ preventScroll: true });
  }

  function stopEditing() {
    if (saving) return;
    editing = undefined;
    // A slow save can go through after the wallet stops waiting for it.
    if (editError) void refresh();
    editError = '';
    if (!shown) restore();
  }

  function restore() {
    void tick().then(() => {
      if (!live || shown || editing) return;
      scroll.scrollTop = returnTop;
      scroll.querySelector<HTMLButtonElement>(returnTarget)?.focus({ preventScroll: true });
    });
  }

  async function choosePoster(next?: File) {
    const target = editing;
    if (!next || !target) return;
    editError = '';
    try {
      const poster = await posterFrom(next);
      if (editing === target) target.poster = poster;
    } catch {
      if (editing === target) editError = t('Choose a JPEG, PNG or WebP picture under 8 MB.');
    }
  }

  async function save() {
    if (!editing || saving || !editing.title.trim()) return;
    const { video, poster } = editing;
    saving = true;
    editError = '';
    try {
      const saved = await call<Edited>('edit', {
        id: video.id, title: editing.title.trim(), description: editing.description.trim(),
        ...(editing.language !== (video.language ?? '') && { language: editing.language }),
        ...(poster && { picture: poster.slice(poster.indexOf(',') + 1) }),
      });
      const change = (list: Video[]) => list.map(v => v.id === saved.id ? { ...v, ...saved } : v);
      if (feed) feed = { ...feed, videos: change(feed.videos) };
      shelves = Object.fromEntries(Object.entries(shelves).map(([k, s]) => [k, { ...s, videos: change(s.videos) }]));
      if (active?.video.id === saved.id) {
        // Keep `active` itself: a new one would reload the player.
        active.video = { ...active.video, ...saved };
        active.description = saved.description;
      }
      saving = false;
      stopEditing();
    } catch (e) { editError = reason(e); }
    finally { saving = false; }
  }

  function choose(next?: File) {
    if (!next) return;
    if (source) URL.revokeObjectURL(source);
    source = '';
    file = undefined;
    if (!next.type.startsWith('video/') || !next.size || (!feed?.unlimited && next.size > 1024 ** 3)) {
      uploadError = t(feed?.unlimited ? 'Choose a video' : 'Choose a video up to 1 GB.');
      return;
    }
    uploadError = '';
    file = next;
    if (!titleEdited || !draft.title.trim()) {
      titleEdited = false;
      draft.title = next.name.replace(/\.[^.]+$/, '').slice(0, 100);
    }
    source = URL.createObjectURL(next);
  }

  function closeUpload() {
    if (source) URL.revokeObjectURL(source);
    source = '';
    file = undefined;
    draft = { title: '', description: '', language: settings.language };
    titleEdited = false;
    uploadError = '';
    uploading = false;
  }

  async function publish() {
    if (!viewer || !file || !feed?.canUpload || !draft.title.trim() || publishing) return;
    const said = { title: draft.title.trim(), description: draft.description.trim(), language: draft.language };
    publishing = true;
    uploadError = '';
    try {
      // Not `call`: once Market has made the video, send it even if this page is gone.
      const ticket: Ticket = await direct('POST', '/orientube/upload', { viewer, ...said });
      uploads.start(file, said.title, ticket);
      if (!live) return;
      closeUpload();
      query = '';
      tab = 'mine';
      scroll.scrollTop = 0;
      void refresh();
    } catch (e) { uploadError = reason(e); }
    finally { publishing = false; }
  }

  const stats = (video: Video) => [views(video.views, say), age(video.created, say)].filter(Boolean).join(' · ');

  function stage(video: Video) {
    if (video.state === 'ready') return stats(video);
    if (video.state === 'failed') return t('Upload failed');
    if (video.state === 'held') return video.takenDown ? t('Taken down by a moderator') + (video.held ? ': ' + video.held : '') : t('A moderator is checking this video');
    const upload = uploads.of(video.id);
    if (upload?.error) return tr(upload.error);
    if (upload && !upload.done) return format('Uploading · {0}%', upload.progress);
    return t(video.waiting && !upload ? 'Upload not finished' : 'Processing…');
  }

  /** Whether Back stays on this page: a video, a creator or a form closes to what was under it. */
  export function inside() {
    if (removing || shareOpen || reporting || judging || people?.dialog || uploading || editing) return true;
    if (shown) return !(shown.video.id === start && leave);
    return !!creator && !(creator.outside && leave);
  }
  export function back() {
    if (removing) { if (!deleting) removing = undefined; return true; }
    if (shareOpen) { shareOpen = false; return true; }
    if (reporting) { reporting = undefined; return true; }
    if (judging) { if (!deciding) judging = undefined; return true; }
    if (people?.dialog) { people.dialog = undefined; return true; }
    if (uploading) {
      if (!publishing) closeUpload();
    } else if (editing) stopEditing();
    else if (shown) {
      const shared = shown.video.id === start && leave;
      dock();
      if (shared) shared();
      else {
        restore();
        // They may have been followed or unfollowed under the player.
        if (key === 'following') void fill();
      }
    } else if (creator) void closeCreator();
    else return false;
    return true;
  }

  export function keyboard(event: KeyboardEvent) {
    if ((shown || creator) && !editing && !shareOpen && !reporting && !judging && !removing && !people?.dialog && event.key === 'Escape' && !document.fullscreenElement) back();
  }
</script>

{#snippet fields(text: { title: string; description: string; language: string }, locked: boolean, typed?: () => void)}
  <label>
    <span class="tube-row">{t('Title')} <small aria-hidden="true">{text.title.length}/100</small></span>
    <input class="field" required maxlength="100" placeholder={t('Give your video a title')}
      disabled={locked} bind:value={text.title} oninput={typed}/>
  </label>
  <label>
    <span class="tube-row"><span>{t('Description')} <small>{t('(optional)')}</small></span><small aria-hidden="true">{text.description.length}/2,000</small></span>
    <textarea use:autoGrow={text.description} class="field" rows="4" maxlength="2000" placeholder={t('Tell members about your video')}
      disabled={locked} bind:value={text.description}></textarea>
  </label>
  <div class="spoken">
    <span>{t('Language spoken in the video')}</span>
    <Dropdown label={t('Language spoken in the video')} options={spoken} value={text.language} text={spoken.some(l => l.value === text.language) ? undefined : text.language && new Intl.DisplayNames(lang, { type: 'language' }).of(text.language) || t('Choose a language')}
      disabled={locked} onchange={language => text.language = language}/>
    <small>{t('Subtitles in every language are made from it.')}</small>
  </div>
{/snippet}

{#snippet editor(change: NonNullable<typeof editing>)}
  <div class="studio" class:below={!!shown}>
    <h2>{t('Edit video')}</h2>
    {#if change.video.state === 'ready'}
      <div class="cover">
        <span class="thumb">
          <Play size={22}/>
          {#if change.poster || change.video.poster}
            <img src={change.poster || change.video.poster} alt={t('Thumbnail')} onerror={e => (e.currentTarget as HTMLImageElement).hidden = true}/>
          {/if}
        </span>
        <label class="pill">
          <ImageUp size={15}/>{t('Change thumbnail')}
          <input type="file" accept="image/jpeg,image/png,image/webp" aria-label={t('Change thumbnail')} disabled={saving}
            onchange={e => {void choosePoster(e.currentTarget.files?.[0]); e.currentTarget.value = '';}}/>
        </label>
      </div>
    {:else}
      <p>{t('You can change the thumbnail when the video finishes processing.')}</p>
    {/if}
    {@render fields(change, saving)}
    {#if editError}<p role="alert">{editError}</p>{/if}
    <div class="tube-row actions">
      <button class="pill" disabled={saving} onclick={stopEditing}>{t('Cancel')}</button>
      <button class="pill publish" onclick={save} disabled={saving || !change.title.trim() || (!change.poster &&
        change.language === (change.video.language ?? '') && change.title.trim() === change.video.title && change.description.trim() === (change.video.description ?? ''))}>{t(saving ? 'Saving…' : 'Save changes')}</button>
    </div>
  </div>
{/snippet}

<!-- On the window: a quick drag is off the bar before it starts. -->
<svelte:window onpointermove={move} onpointerup={drop} onpointercancel={drop}/>
<div class="tube cbx-page" class:away>
  <header data-tauri-drag-region>
    {#if !away}
    {@render menu()}
    {#if !phone && (shown || uploading || editing || creator)}
      <button class="return" bind:this={backButton} disabled={publishing || saving} onclick={back}>
        <ArrowLeft size={17}/>{shown && editing ? t('Back to video') : shown && shown.video.id === start && leave ? t('Back') : creator?.outside && leave && !shown && !editing ? t('Back') : creator && (shown || editing) ? format('Back to {0}', creator.name) : creator?.from ? t('Back to video') : mine ? format('Back to {0}', t('My videos')) : tab === 'review' ? format('Back to {0}', t('Review')) : tab === 'following' ? format('Back to {0}', t('Following')) : t(query ? 'Back to results' : 'Back to videos')}
      </button>
    {:else}
      <h1><Clapperboard size={17}/>{t('OrienTube')}</h1>
    {/if}
    <span class="drag" data-tauri-drag-region></span>
    {@render banner?.(false, true)}
    {/if}
  </header>
  <div class="stream" bind:this={scroll}>
    <div class="inside" class:watching={!!shown && !uploading && beside.length > 0}>
      {#if active}
        <div class="player" class:mini class:pip class:left={!place.right} class:top={!place.bottom} class:moving={!!drag} bind:this={player}
          style:transform={drag?.moving ? `translate(${drag.dx}px, ${drag.dy}px)` : undefined}>
          <div class="cinema">
            {#key active}
              <iframe use:monitorPlayer title={titled(active.video)} src={active.src} allow="autoplay; fullscreen; picture-in-picture; encrypted-media" allowfullscreen referrerpolicy="origin" sandbox="allow-scripts allow-same-origin allow-presentation"></iframe>
            {/key}
            {#if playerState === 'loading'}
              <span class="opening" role="status">{t('Loading…')}</span>
            {:else if playerState === 'blocked'}
              <span class="opening" role="alert">{t('The wallet blocked the video player. Quit and reopen Orien Wallet.')}</span>
            {/if}
          </div>
          {#if mini}
            <!-- Dragged by this bar: the picture's own clicks belong to Bunny's controls. -->
            <div class="bar" role="group" aria-label={t('OrienTube')} onpointerdown={grab}>
              <button class="name" title={t('Back to video')} aria-label={t('Back to video') + ': ' + titled(active.video)} onclick={expand}>
                <strong dir="auto">{titled(active.video)}</strong><span>{active.video.creator}</span>
              </button>
              <button class="tool" title={t('Back to video')} aria-label={t('Back to video')} onclick={expand}><Expand size={15}/></button>
              <button class="tool" title={t('Close')} aria-label={t('Close')} onclick={() => { active = undefined; docked = false; }}><X size={17}/></button>
            </div>
          {/if}
        </div>
      {/if}
      {#if !viewer}
        <MembersOnly why={t('Sign in to Orien Network with your wallet to watch community videos.')} {signIn}/>
      {:else if uploading}
        <div class="studio">
          <h2>{t('Upload video')}</h2>
          {#if source}
            <video src={source} controls playsinline preload="metadata" aria-label={t('Upload video')}><track kind="captions"/></video>
          {/if}
          <label class="picker" class:replace={!!source}>
            <Clapperboard size={source ? 16 : 32}/>{t(source ? 'Choose another video' : 'Choose a video')}
            <input type="file" accept="video/*" aria-label={t('Choose a video')} disabled={publishing} onchange={e => {choose(e.currentTarget.files?.[0]); e.currentTarget.value = '';}}/>
            {#if !source && !feed?.unlimited}<small>{t('Up to 1 GB')}</small>{/if}
          </label>
          {@render fields(draft, publishing, () => titleEdited = true)}
          {#if uploadError}<p role="alert">{uploadError}</p>{/if}
          {#if feed?.canUpload}
            <p>{t(portal ? 'Members will see this video under your Orien name when processing finishes. Keep this page open until it’s uploaded.' : 'Members will see this video under your Orien name when processing finishes. Keep Orien Wallet open until it’s uploaded.')}</p>
            <button class="pill publish" disabled={publishing || !file || !draft.title.trim()} onclick={publish}>{t(publishing ? 'Starting…' : 'Publish to OrienTube')}</button>
          {:else if feed}
            <p>{t(feed.configured ? 'You can’t upload videos right now.' : 'Publishing isn’t connected yet.')}</p>
          {/if}
        </div>
      {:else if shown}
        {@const playing = shown.video}
        {@const plain = original === playing.id}
        {@const about = words.of(lang, playing.id, shown.description)}
        <div class="watch">
          {#if playerState === 'slow'}
            <div class="tube-row"><p role="status">{t('Still waiting for the player?')}</p>
              <button class="pill" disabled={!!pending} onclick={() => play(playing)}>{t('Try again')}</button>
            </div>
          {/if}
          {#if editing}
            {@render editor(editing)}
          {:else}
            <div class="info tube-row">
              <div><h2 dir="auto">{plain ? playing.title : titled(playing)}</h2>
                <span class="stats">{stats(playing)}</span>
                {#if people}<Maker name={playing.creator} {viewer} open={() => openCreator(playing.creator, playing)}/>
                {:else}<button class="by maker" onclick={() => openCreator(playing.creator, playing)}>{playing.creator}</button>{/if}
              </div>
              <div class="tube-row">
                {#if scope?.send && playing.state === 'ready'}<button class="pill" title={t('Share')} aria-label={t('Share')} aria-haspopup="dialog" onclick={() => shareOpen = true}><Share2 size={16}/></button>{/if}
                {#if !playing.mine && playing.state === 'ready'}<button class="pill" title={t('Report')} aria-label={t('Report')} aria-haspopup="dialog" onclick={() => reporting = { id: playing.id, about: titled(playing) }}><Flag size={16}/></button>{/if}
                {#if moderator && !playing.mine && playing.state === 'ready'}<button class="pill" title={t('Take down')} aria-label={t('Take down')} disabled={deciding} onclick={() => takeDown(playing)}><ShieldCheck size={16}/></button>{/if}
                {#if playing.mine}<button class="pill" title={t('Edit')} aria-label={t('Edit')} onclick={() => edit({ ...playing, description: shown?.description })}><Pencil size={16}/></button>
                  <button class="pill" title={t('Delete')} aria-label={t('Delete')} onclick={() => askRemove(playing)}><Trash size={16}/></button>{/if}
              </div>
            </div>
            {#if shown.description}<p class="description" dir="auto">{!plain && about || shown.description}</p>{/if}
            {#if about || words.of(lang, playing.id, playing.title)}
              <button class="original" onclick={() => original = plain ? '' : playing.id}>{t(plain ? 'Show translation' : 'Show original')}</button>
            {/if}
          {/if}
          {#if error}<p role="alert">{error}</p>{/if}
          {#key playing.id}
            <Comments {viewer} {picture} {reason} request={payload => call('comments', { ...payload, id: playing.id })}
              report={(comment, about) => reporting = { id: playing.id, about, comment }}/>
          {/key}
        </div>
        {#if beside.length}
          <aside class="beside" aria-label={t('More videos')}>
            <h3>{t('More videos')}</h3>
            {#each beside as video (video.id)}
              <article>
                <!-- The title right beside it is the same button for a keyboard or a screen reader. -->
                <button class="still" tabindex="-1" aria-hidden="true" disabled={!!pending || !!editing} onclick={() => play(video)}>
                  <span class="thumb">
                    <Play size={18}/>
                    {#if video.poster}<img src={video.poster} alt="" loading="lazy" onerror={e => (e.currentTarget as HTMLImageElement).hidden = true}/>{/if}
                    {#if video.seconds}<small>{duration(video.seconds)}</small>{/if}
                  </span>
                </button>
                <div>
                  <button class="name" disabled={!!pending || !!editing} title={titled(video)} onclick={() => play(video)}><strong dir="auto">{titled(video)}</strong></button>
                  <button class="by" onclick={() => openCreator(video.creator, playing)}>{video.creator}</button>
                  <span class="stats">{stats(video)}</span>
                </div>
              </article>
            {/each}
          </aside>
        {/if}
      {:else if editing}
        {@render editor(editing)}
      {:else if starting}
        <p role="status">{t('Opening…')}</p>
      {:else}
        {#if creator}
          {@const count = listed?.total ?? (feed && !filling ? videos.length : undefined)}
          {#if people}
            {#key creator.name}
              <Creator name={creator.name} {viewer} edit={signIn}
                videos={count === undefined ? '' : count === 1 ? t('1 video') : format('{0} videos', count)}/>
            {/key}
          {:else}<h2 class="plain">{creator.name}</h2>{/if}
        {:else}
          <div class="tube-row toolbar">
            <div class="tube-row">
              <button class="pill" aria-pressed={tab === 'latest'} onclick={() => show('latest')}>{t('Latest')}</button>
              <button class="pill" aria-pressed={tab === 'following'} onclick={() => show('following')}>{t('Following')}</button>
              <button class="pill" aria-pressed={mine} onclick={() => show('mine')}>{t('My videos')}</button>
              {#if moderator}<button class="pill" aria-pressed={tab === 'review'} onclick={() => show('review')}>{t('Review')}{#if feed?.reviews}<b class="waiting">{feed.reviews}</b>{/if}</button>{/if}
            </div>
            <label class="search"><Search size={16}/><input aria-label={t('Search videos or creators')} type="search" placeholder={t('Search videos or creators')} bind:value={query}/></label>
            <button class="pill" aria-label={t('Translate videos and comments')} title={t('Translate videos and comments')} aria-pressed={words.on}
              disabled={switching} onclick={toggleTranslation}><Languages size={15}/></button>
            <button class="pill again" aria-label={t('Refresh')} disabled={loading} onclick={refresh}><Refresh size={15}/></button>
            <button class="pill publish" title={t('Upload')} disabled={!feed} onclick={() => {uploading = true; scroll.scrollTop = 0;}}><Upload size={15}/><span>{t('Upload')}</span></button>
          </div>
        {/if}
        {#if error}<p role="alert">{error}</p>{/if}
        {#if featured && tab === 'latest' && !query && !creator}
          <div class="feature">
            {#if featured.poster}<img src={featured.poster} alt="" onerror={e => (e.currentTarget as HTMLImageElement).hidden = true}/>{/if}
            <!-- The whole picture plays the video; the creator's name on it opens their page. -->
            <button class="whole" aria-label={t('Watch now') + ': ' + titled(featured)} onclick={() => play(featured, true)} disabled={!!pending}></button>
            <span class="details"><small>{t('Featured video')}{featured.views === undefined ? '' : ' · ' + views(featured.views, say)}</small><strong dir="auto">{titled(featured)}</strong>
              <button class="by" data-creator={featured.id} onclick={() => openCreator(featured.creator, featured)}>{featured.creator}</button>
              <span class="watch-btn"><Play size={15} fill="currentColor"/>{t(pending === featured.id ? 'Opening…' : 'Watch now')}</span>
            </span>
          </div>
        {/if}
        {#if tab === 'review' && !creator}
          {#if reviews}<Review items={reviews.filter(r => (r.video.title + ' ' + r.video.creator).toLowerCase().includes(query.trim().toLowerCase()))} busy={!!pending || deciding} play={item => play(item.video)} decide={judge}/>
          {:else if !error}<p role="status">{t('Loading…')}</p>{/if}
        {:else if (loading && !feed) || (filling && !videos.length && !query)}<p role="status">{t('Loading…')}</p>
        {:else if !videos.length && !error}
          <div class="empty">
            <Clapperboard size={36}/>
            <h2>{t(creator ? 'No videos right now' : query ? 'No matching videos' : mine ? 'No uploads yet' : tab === 'following' ? 'No videos from people you follow' : 'The first screening awaits')}</h2>
            <p>{t(creator ? 'New videos will show here.' : query ? 'Try a different title or creator.' : tab === 'following' ? 'Follow a creator and their videos show up here. Your bell tells you about new ones.' : 'Only signed-in members with a verified Orien wallet can browse.')}</p>
          </div>
        {:else}
          <div class="shelf">
            {#each videos as video (video.id)}
              {@const upload = video.state === 'processing' ? uploads.of(video.id) : undefined}
              {@const sending = !!upload && !upload.done && !upload.error}
              <article>
                <button class="item" data-video={video.id} disabled={!!pending || video.state !== 'ready'} onclick={() => play(video)}>
                  <span class="thumb">
                    <Play size={22}/>
                    {#if video.poster && video.state === 'ready'}<img src={video.poster} alt="" loading="lazy" onerror={e => (e.currentTarget as HTMLImageElement).hidden = true}/>{/if}
                    {#if video.seconds}<small>{duration(video.seconds)}</small>{/if}
                  </span>
                  <strong dir="auto">{titled(video)}</strong>
                  {#if creator || video.state !== 'ready'}
                    <span>{stage(video)}</span>
                  {/if}
                </button>
                {#if sending}<progress value={upload?.progress} max="100" aria-label={stage(video)}></progress>
                {:else if upload?.error}<button class="pill" onclick={() => upload.send()}>{t('Try again')}</button>{/if}
                {#if !creator && video.state === 'ready'}
                  <button class="by" data-creator={video.id} onclick={() => openCreator(video.creator, video)}>{video.creator}</button>
                  <span class="stats">{stats(video)}</span>
                {/if}
                {#if video.mine}
                    <div class="tools">
                      {#if video.state === 'ready' || video.state === 'processing'}<button aria-label={t('Edit') + ': ' + titled(video)} title={t('Edit')} onclick={() => edit(video)}><Pencil size={15}/></button>{/if}
                      <button aria-label={t(sending ? 'Stop upload' : 'Delete') + ': ' + titled(video)} title={t(sending ? 'Stop upload' : 'Delete')} onclick={() => askRemove(video)}><Trash size={15}/></button>
                    </div>
                {/if}
              </article>
            {/each}
          </div>
        {/if}
        {#if listed?.more}
          <button class="pill older" disabled={filling} onclick={() => fill(true)}>{t(filling ? 'Loading…' : 'Show older videos')}</button>
        {/if}
      {/if}
    </div>
  </div>
</div>

{#if people}
  {#if people.dialog}{#key people.dialog}<Dialog dialog={people.dialog}/>{/key}{/if}
  {#if people.status}<Toast><div class="toast" role="status">{tr(people.status)}</div></Toast>{/if}
{/if}

{#if removing}
  {@const upload = removing.state === 'processing' ? uploads.of(removing.id) : undefined}
  {@const sending = !!upload && !upload.done && !upload.error && !deleting}
  <Modal title={t(sending ? 'Stop this upload?' : 'Delete this video?')} subtitle={titled(removing)} z={42} size="sm" busy={deleting}
    close={() => removing = undefined}>
    <p>{t(sending ? 'The video won’t be published.' : 'It’s removed from OrienTube for everyone. This can’t be undone.')}</p>
    {#if removeError}<p class="problem" role="alert">{removeError}</p>{/if}
    {#snippet footer()}
      <button class="action danger" disabled={deleting} onclick={remove}>{t(deleting ? 'Deleting…' : sending ? 'Stop upload' : 'Delete')}</button>
      <button class="action" data-autofocus disabled={deleting} onclick={() => removing = undefined}>{t('Cancel')}</button>
    {/snippet}
  </Modal>
{/if}

{#if reporting}
  {@const it = reporting}
  <Report comment={it.comment !== undefined} about={it.about} {reason} close={() => reporting = undefined}
    send={why => call('feed', { report: { id: it.id, comment: it.comment, reason: why } })}/>
{/if}

{#if judging}
  {@const { item, decision } = judging}
  <Modal title={t(item.comment ? 'Delete comment and any replies?' : decision === 'hide' ? 'Take down this video?' : 'Delete this video?')}
    subtitle={item.comment?.body ?? item.video.title} z={42} size="sm" busy={deciding} close={() => judging = undefined}>
    {#if decision === 'hide'}
      <p>{t('Nobody can watch it until a moderator allows it again. Its creator sees your reason.')}</p>
      <textarea use:autoGrow={judgeReason} class="tube-reason" rows="2" maxlength="300" placeholder={t('Reason (optional)')} aria-label={t('Reason (optional)')}
        disabled={deciding} bind:value={judgeReason}></textarea>
    {:else if !item.comment}<p>{t('It’s removed from OrienTube for everyone. This can’t be undone.')}</p>{/if}
    {#if judgeError}<p class="problem" role="alert">{judgeError}</p>{/if}
    {#snippet footer()}
      <button class="action danger" disabled={deciding} onclick={() => settle(item, decision)}>{t(decision === 'hide' ? 'Take down' : deciding ? 'Deleting…' : 'Delete')}</button>
      <button class="action" data-autofocus disabled={deciding} onclick={() => judging = undefined}>{t('Cancel')}</button>
    {/snippet}
  </Modal>
{/if}

{#if shareOpen && active && viewer}
  {@const video = active.video}
  <ShareDialog {viewer} url={videoLink(video.id)} name={t('OrienTube') + ' · ' + video.creator} title={titled(video)} close={() => shareOpen = false}>
    {#snippet preview()}
      <div class="share-screen">
        <Play size={30}/>
        {#if video.poster}<img src={video.poster} alt={video.title} draggable="false" onerror={e => (e.currentTarget as HTMLImageElement).hidden = true}/>{/if}
      </div>
    {/snippet}
  </ShareDialog>
{/if}

<style>
  :global(.tube-reason) { box-sizing:border-box; display:block; width:100%; margin-top:12px; padding:11px 14px; border:1px solid var(--stroke); border-radius:10px; background:var(--surface); color:var(--ink); font:inherit; line-height:1.5; resize:none; overflow-y:hidden; }
  .waiting { min-width:18px; padding:0 5px; border-radius:9px; background:var(--accent); color:var(--on-accent, #000); font-size:11.5px; font-weight:650; line-height:18px; text-align:center; }
  .share-screen { position:relative; display:grid; place-items:center; aspect-ratio:16 / 9; overflow:hidden; color:var(--ink); background:var(--screen-art); }
  .share-screen img { position:absolute; inset:0; }
  .tube { display:flex; flex-direction:column; height:100%; min-height:0; min-width:0; color:var(--ink); container:tube / inline-size; font-size:14px; }
  header, h1, .tube-row, .pill, .search, .details small, .watch-btn { display:flex; align-items:center; gap:8px; }
  header { flex:none; height:50px; padding:0 20px 0 var(--traffic,26px); border-bottom:1px solid var(--stroke); }
  h1 { margin:0; font-size:13px; font-weight:540; white-space:nowrap; }
  .drag { flex:1; align-self:stretch; }
  .stream { flex:1; min-height:0; overflow-y:auto; overscroll-behavior:contain; }
  .inside { --tube-gutter:clamp(14px,3cqi,40px); margin-left:var(--inset,0px); padding:var(--tube-gutter); padding-bottom:calc(36px + var(--safe-bottom,0px)); }
  .tube-row { justify-content:space-between; }
  .toolbar { flex-wrap:wrap; margin-bottom:20px; }
  .tube button { cursor:pointer; color:inherit; font:inherit; border:none; background:transparent; padding:0; }
  .tube .return { display:flex; align-items:center; gap:8px; font-size:13px; font-weight:550; border-radius:9px; padding:8px 10px; }
  .tube .return:hover { background:var(--selected); }
  .tube button:disabled, .picker:has(:disabled) { cursor:default; opacity:.55; }
  .tube .pill, .search, .watch-btn { box-sizing:border-box; min-height:38px; padding:0 14px; border:1px solid var(--stroke); border-radius:22px; background:var(--panel); font-size:13px; font-weight:550; white-space:nowrap; }
  .tube .pill { justify-content:center; width:auto; }
  .tube .pill[aria-label] { padding:0; width:38px; }
  .tube .pill[aria-pressed=true], .tube .pill:not(:disabled):hover { background:var(--selected); }
  .tube .pill[aria-pressed=false] { background:transparent; border-color:transparent; color:var(--quiet); }
  .tube .pill.publish { color:var(--background); background:var(--ink); border-color:transparent; }
  .tube .pill.publish:not(:disabled):hover { background:var(--ink); opacity:.85; }
  .tube [role=alert], .problem { color:var(--danger); }
  .search { margin-left:auto; width:clamp(200px,35%,380px); min-width:0; color:var(--quiet); }
  .tube input { color:var(--ink); min-width:0; width:100%; padding:0; font:inherit; background:transparent; border:0; }
  .search input { outline:none; }
  .tube button:focus-visible, .field:focus-visible, .picker:focus-within { outline:2px solid var(--ink); outline-offset:2px; }
  .search:focus-within { border-color:var(--ink); }
  .tube :is(h2, strong, p, .details, .item) { overflow-wrap:anywhere; }
  .tube h2 { font-size:clamp(19px,3cqi,26px); letter-spacing:-.025em; line-height:1.18; font-weight:600; margin:0; }
  .tube p { color:var(--quiet); line-height:1.5; margin:6px 0; }
  .tube .by { max-width:100%; font-size:13px; text-align:left; color:var(--quiet); overflow-wrap:anywhere; }
  .tube .by:hover { color:var(--ink); }
  article > .by { display:block; margin-top:5px; }
  .stats { display:block; margin-top:3px; color:var(--quiet); font-size:13px; }
  .info .stats { margin-top:7px; }
  .tube .maker { display:flex; align-items:center; gap:10px; margin-top:12px; font-size:14px; font-weight:570; color:var(--ink); }
  .tube .maker:hover { opacity:.8; }
  .tube .details .by { pointer-events:auto; font-size:14px; color:white; }
  .tube .details .by:hover { color:white; }
  .tube .whole { position:absolute; inset:0; z-index:1; border-radius:18px; }
  .tube .whole:focus-visible { outline-offset:-4px; outline-color:white; }
  .tube .plain { margin-bottom:20px; }
  .toast { width:fit-content; border:1px solid var(--stroke); background:var(--rail); box-shadow:0 4px 15px #0003; border-radius:7px; padding:9px 14px; }
  .tube .feature, .thumb, .empty { position:relative; overflow:hidden; border-radius:18px; background:var(--screen-art); color:var(--ink); }
  .tube .feature { color:white; }
  .tube .feature { display:flex; width:100%; text-align:left; align-items:end; min-height:clamp(240px,34cqi,425px); margin-bottom:24px; }
  .tube img { position:absolute; inset:0; width:100%; height:100%; object-fit:cover; }
  .feature::after { content:''; position:absolute; inset:0; background:linear-gradient(85deg,rgba(10,8,20,.92),rgba(10,8,20,.58) 43%,transparent 90%),linear-gradient(transparent 52%,rgba(10,8,20,.47)); }
  .details { position:relative; z-index:2; pointer-events:none; display:grid; justify-items:start; gap:8px; width:min(86%,680px); padding:clamp(20px,4cqi,50px); }
  .details small { font-size:12px; font-weight:550; }
  .details strong { font-size:clamp(24px,4.6cqi,48px); font-weight:620; line-height:1.1; letter-spacing:-.036em; }
  .watch-btn { margin-top:12px; padding:0 18px; background:white; color:#13141f; }
  .watch { margin-bottom:26px; }
  .cinema { position:relative; }
  /* More videos: a column beside the player where there's room, else under the comments. The player's
     frame may never move in the document, so the page places it instead. */
  .beside { display:grid; align-content:start; gap:14px; min-width:0; }
  .beside h3 { margin:0; font-size:15px; font-weight:600; letter-spacing:-.015em; }
  .beside article { display:grid; grid-template-columns:minmax(0,9.5rem) minmax(0,1fr); gap:12px; align-items:start; }
  .beside article > div { min-width:0; }
  .tube .beside .still { display:block; width:100%; }
  .beside .thumb { margin:0; border-radius:10px; }
  .beside .thumb small { right:6px; bottom:6px; padding:2px 5px; font-size:11.5px; }
  .tube .beside .name { display:block; width:100%; text-align:left; }
  .beside strong { display:-webkit-box; -webkit-box-orient:vertical; -webkit-line-clamp:2; line-clamp:2; overflow:hidden; font-size:13.5px; font-weight:590; line-height:1.35; }
  .tube .beside .by { display:block; margin-top:4px; font-size:12.5px; }
  .beside .stats { margin-top:2px; font-size:12.5px; }
  @container tube (min-width:900px) {
    .watching { display:grid; grid-template-columns:minmax(0,1fr) clamp(290px,29cqi,400px); grid-template-rows:auto 1fr; column-gap:clamp(20px,2.4cqi,32px); }
    .watching > .player:not(.mini) { grid-area:1 / 1; }
    .watching > .watch { grid-area:2 / 1; min-width:0; --tube-side:0px; }
    .watching > .beside { grid-area:1 / 2 / span 2; }
    .watching .beside article { grid-template-columns:minmax(0,44%) minmax(0,1fr); }
  }
  .tube { position:relative; }
  .tube.away { visibility:hidden; }
  .player.mini { visibility:visible; position:absolute; z-index:3; right:16px; bottom:16px; width:min(320px,calc(100% - 32px)); overflow:hidden;
    border:1px solid var(--stroke); border-radius:14px; background:var(--rail); box-shadow:0 12px 40px #0007; }
  .player.mini.left { right:auto; left:calc(16px + var(--inset,0px)); }
  .player.mini.top { bottom:auto; top:66px; }
  .player.pip { position:fixed; inset:0; z-index:99; background:#000; }
  .player.pip .cinema, .player.pip iframe { width:100%; height:100%; aspect-ratio:auto; border-radius:0; }
  .player.mini iframe { border-radius:0; }
  .player.moving iframe { pointer-events:none; }
  .bar { display:flex; align-items:center; gap:2px; padding:6px 6px 6px 12px; cursor:grab; touch-action:none; user-select:none; -webkit-user-select:none; }
  .moving .bar { cursor:grabbing; }
  .tube .bar .name { flex:1; min-width:0; display:grid; gap:1px; text-align:left; cursor:inherit; }
  .bar .name > * { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .bar strong { font-size:13px; font-weight:570; }
  .bar span { font-size:12px; color:var(--quiet); }
  .tube .bar .tool { flex:none; display:grid; place-items:center; width:32px; height:32px; border-radius:9px; color:var(--quiet); }
  .tube .bar .tool:hover { background:var(--selected); color:var(--ink); }
  .opening { position:absolute; inset:0; display:grid; place-items:center; color:#eee; text-align:center; padding:16px; max-width:48ch; margin:auto; pointer-events:none; }
  .player iframe, .studio video { display:block; width:100%; aspect-ratio:16 / 9; background:#050509; border:0; border-radius:14px; }
  .info { margin-top:clamp(20px,2.5cqi,28px); }
  .info.tube-row { align-items:start; }
  .info > div { min-width:0; }
  .info > div:last-child { flex:none; }
  .info p { margin:10px 0 0; }
  .tube .watch .original { margin-top:8px; padding:0; border:0; background:transparent; color:var(--quiet); font:inherit; font-size:12.5px; cursor:pointer; }
  .tube .watch .original:hover { color:var(--ink); }
  .watch .description { margin:14px 0 0; color:var(--ink); white-space:pre-wrap; user-select:text; -webkit-user-select:text; }
  .shelf { display:grid; grid-template-columns:repeat(auto-fill,minmax(min(100%,250px),1fr)); gap:24px 16px; }
  .tube .older { margin:28px auto 0; }
  article { position:relative; min-width:0; }
  .tube .item { display:grid; gap:5px; width:100%; text-align:left; color:var(--quiet); font-size:13px; }
  .item strong { font-size:15px; font-weight:590; color:var(--ink); }
  .thumb { display:grid; place-items:center; width:100%; aspect-ratio:16 / 9; border-radius:12px; margin-bottom:5px; }
  .thumb small { position:absolute; right:8px; bottom:8px; border-radius:5px; background:rgba(9,8,16,.78); padding:3px 6px; color:white; font-size:12px; font-variant-numeric:tabular-nums; }
  .tools { position:absolute; top:8px; right:8px; display:flex; gap:6px; }
  .tube .tools button { border-radius:50%; display:grid; place-items:center; width:36px; height:36px; background:rgba(9,8,16,.78); color:white; }
  .empty { display:flex; flex-direction:column; align-items:center; justify-content:center; text-align:center; min-height:clamp(260px,40cqi,440px); padding:24px; gap:12px; }
  .empty p { color:var(--quiet); max-width:35ch; margin:0 0 10px; }
  .studio { display:grid; gap:16px; width:min(100%,680px); margin:0 auto; }
  .studio.below { margin:clamp(20px,2.5cqi,28px) 0 0; }
  .studio label:not(.pill), .spoken { display:grid; gap:8px; font-weight:550; min-width:0; }
  .cover { display:flex; flex-wrap:wrap; align-items:center; gap:16px; }
  .cover .thumb { width:min(100%,280px); margin:0; }
  .cover .pill { position:relative; overflow:hidden; cursor:pointer; }
  .cover .pill input { position:absolute; inset:0; height:100%; opacity:0; cursor:pointer; }
  .cover .pill:focus-within { outline:2px solid var(--ink); outline-offset:2px; }
  .actions { justify-content:end; }
  /* Its own shape, never bars: as wide as the form, or as tall as leaves room for it. */
  .studio video { justify-self:center; width:auto; max-width:100%; max-height:clamp(200px,50vh,480px); aspect-ratio:auto; }
  .studio small { color:var(--quiet); font-size:12px; font-weight:450; font-variant-numeric:tabular-nums; }
  .studio .field { box-sizing:border-box; width:100%; min-height:44px; padding:11px 14px; border:1px solid var(--stroke); border-radius:10px; background:var(--panel); color:var(--ink); font:inherit; font-weight:400; line-height:1.5; }
  .studio textarea.field { resize:none; overflow-y:hidden; }
  .field::placeholder { color:var(--quiet); }
  .picker { position:relative; justify-items:center; padding:clamp(20px,4vh,36px) 12px; border:1px dashed var(--quiet); border-radius:16px; background:var(--panel); }
  .picker.replace { display:flex; justify-content:center; border:none; padding:12px; }
  .picker input { cursor:pointer; position:absolute; inset:0; height:100%; opacity:0; }
  progress { appearance:none; -webkit-appearance:none; display:block; width:100%; height:4px; margin-top:10px; border:none; border-radius:99px; overflow:hidden; background:var(--stroke); }
  progress::-webkit-progress-bar { background:var(--stroke); }
  progress::-webkit-progress-value { background:var(--ink); border-radius:99px; }
  progress::-moz-progress-bar { background:var(--ink); border-radius:99px; }
  article > .pill { margin-top:10px; }
  @container tube (max-width:640px) {
    .toolbar { gap:10px 6px; }
    .toolbar .tube-row { gap:0; }
    .toolbar .pill { padding:0 10px; min-height:42px; }
    .search { order:1; width:100%; height:42px; }
    .search input { font-size:16px; }
    .toolbar > .search + .pill { margin-left:auto; }
    .details { width:100%; }
    .feature::after { background:linear-gradient(transparent,rgba(10,8,20,.7) 48%,rgba(10,8,20,.9)); }
    .shelf { grid-template-columns:repeat(auto-fill,minmax(min(100%,200px),1fr)); }
  }
  /* A phone: the lists in one row, search with its two buttons in the next. */
  @container tube (max-width:480px) {
    .toolbar { flex-wrap:wrap; gap:10px 8px; }
    .toolbar > .tube-row { width:100%; justify-content:flex-start; overflow-x:auto; scrollbar-width:none; }
    .toolbar .tube-row .pill { flex:none; }
    .toolbar .search { order:0; flex:1; width:auto; }
    .toolbar .again, .toolbar .publish span { display:none; }
    .toolbar > .pill { flex:none; width:42px; padding:0; margin:0 !important; }
    .info.tube-row { flex-wrap:wrap; gap:16px 8px; }
    .info > div { width:100%; }
    .info .pill[aria-label] { width:42px; min-height:42px; }
    .info > div:last-child { flex-wrap:wrap; justify-content:flex-start; }
    .info > div:last-child:empty { display:none; }
  }
  @container tube (max-width:355px) {
    .toolbar .pill { padding:0 7px; font-size:12px; gap:4px; }
  }
</style>
