import type { Display } from '../../preferences.svelte.ts';
import { direct, type Market } from '../orienverse/market.ts';

/** What a shared video's card shows. Playing it needs a separate grant from the Market. */
export type TubeVideo = { id: string; title: string; creator: string; poster: string | null; seconds: number | null; state: string };
export type SharedVideo = { video: string; url: string; caption: string };

// Apps that don't know this link, and the website, open Community from it.
// The video itself stays behind the wallet's sign-in: its id alone plays nothing.
const guid = '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}';
const link = new RegExp('(?:^|\\n)(https://orien\\.network/community/\\?video=(' + guid + '))$');
/** The signed player. The app blocks any other address (`orientube_player` in live.rs), so a
 *  change here, even one more parameter, needs the same change there and a new build of the app. */
export const playerUrl = (library: number, id: string, token: string, expires: number, captions?: string | null, at: At | undefined = globalThis.location) => {
  // Which subtitles it opens with, as Bunny names them.
  const track = captions && /^[a-z]{2,3}$/.test(captions) ? captions : '';
  return packaged(at) ? `https://orien.network/embed/orientube/#${library}/${id}/${token}/${expires}${track && '/' + track}`
    : `https://player.mediadelivery.net/embed/${library}/${id}?token=${token}&expires=${expires}&autoplay=true${track && '&captions=' + track}`;
};
/** Where a video that comes back from Android's picture in picture had got to (VideoActivity.kt). */
export const resume = { id: '', at: 0 };
/** The bundled app gives Bunny no web address as referrer, and Bunny then refuses to play.
 *  There a page on our site holds the player (web/public/embed/orientube). */
type At = Pick<Location, 'protocol' | 'hostname'>;
const packaged = (at?: At) => at?.protocol === 'tauri:' || at?.hostname === 'tauri.localhost';
export const playerOrigins = ['https://player.mediadelivery.net', 'https://orien.network'];
export const videoLink = (id: string) => 'https://orien.network/community/?video=' + id;

/** The video a post or message shares: only an exact link on its last line counts. */
export function sharedVideo(body?: string | null): SharedVideo | undefined {
  const match = link.exec(body ?? '');
  if (!body || !match) return;
  return { video: match[2]!, url: match[1]!, caption: body.slice(0, match.index).trimEnd() };
}

export function duration(seconds: number) {
  return Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0');
}

/** How long ago, from unix seconds. */
export function age(created: number, { t, settings }: Pick<Display, 't' | 'settings'>) {
  const seconds = Date.now() / 1000 - created;
  if (seconds < 60) return t('Just now');
  const [size, unit] = seconds < 3600 ? [60, 'minute'] as const : seconds < 86400 ? [3600, 'hour'] as const : [86400, 'day'] as const;
  return new Intl.RelativeTimeFormat(settings.language).format(-Math.floor(seconds / size), unit);
}

/** "1.2K views". Nothing from a Market that doesn't count them. */
export function views(n: number | undefined, { t, format, settings }: Pick<Display, 't' | 'format' | 'settings'>) {
  if (n === undefined) return '';
  return n === 1 ? t('1 view') : format('{0} views', new Intl.NumberFormat(settings.language, { notation: 'compact', maximumFractionDigits: 1 }).format(n));
}

/** What to watch beside `playing`: up to three more by the same creator first, newest first, then the
 *  others, where being new and being watched both count: ten times the views makes up for five days. */
export function recommended<T extends { id: string; creator: string; state: string; created: number; views?: number }>(
  videos: readonly T[], playing: { id: string; creator: string }, most = 12): T[] {
  const others = videos.filter(v => v.state === 'ready' && v.id !== playing.id);
  const same = others.filter(v => v.creator === playing.creator).sort((a, b) => b.created - a.created).slice(0, 3);
  const rank = (v: T) => v.created / 432_000 + Math.log10(1 + (v.views ?? 0));
  const rest = others.filter(v => !same.includes(v)).sort((a, b) => rank(b) - rank(a));
  return [...same, ...rest].slice(0, most);
}

/** How many videos the Market's list holds: older ones are reached by creator or by id. */
export const newest = 200;

// Every card of one account shares a single read of the list. Signed thumbnails
// last 15 minutes, so a list is kept for 10.
const lists = new Map<number, { at: number; videos: Promise<TubeVideo[]> }>();
function list(viewer: number, seconds: number, ask: Market) {
  const kept = lists.get(viewer);
  if (kept && Date.now() - kept.at < seconds * 1000) return kept.videos;
  const videos = ask('POST', '/orientube/feed', { viewer }).then(answer => {
    if (answer?.viewer !== viewer || !Array.isArray(answer.videos)) throw 'unavailable';
    return answer.videos as TubeVideo[];
  });
  const entry = { at: Date.now(), videos };
  lists.set(viewer, entry);
  // A failed read is tried again by cards drawn half a minute later.
  videos.catch(() => { entry.at = Date.now() - 570_000; });
  return videos;
}

// A video older than the list holds is asked for by itself, once a minute at most.
const singles = new Map<string, { at: number; video: Promise<TubeVideo | undefined> }>();
export function oneVideo<T extends TubeVideo = TubeVideo>(viewer: number, id: string, ask: Market = direct): Promise<T | undefined> {
  return ask('POST', '/orientube/feed', { viewer, id }).then(answer => {
    if (answer?.viewer !== viewer || !Array.isArray(answer.videos)) throw 'unavailable';
    // A Market from before this existed answers with the usual list.
    return (answer.videos as T[]).find(v => v.id === id && v.state === 'ready');
  });
}

/** The newest finished videos of one person, and how many they have in all. */
export async function videosBy<T extends TubeVideo = TubeVideo>(viewer: number, creator: string, ask: Market = direct) {
  const answer = await ask('POST', '/orientube/feed', { viewer, creator });
  if (answer?.viewer !== viewer || !Array.isArray(answer.videos)) throw 'unavailable';
  // A Market from before creators had pages answers with everyone's videos.
  const videos = (answer.videos as T[]).filter(v => v.creator === creator && v.state === 'ready');
  return { videos, total: typeof answer.total === 'number' ? answer.total as number : videos.length };
}

/** One finished video as `viewer` sees it, or undefined if it's gone. Rejects when the list can't be read. */
export async function findVideo(viewer: number, id: string, ask: Market = direct): Promise<TubeVideo | undefined> {
  const at = (videos: TubeVideo[]) => videos.find(v => v.id === id && v.state === 'ready');
  // It may have been published since the list was read.
  const known = at(await list(viewer, 600, ask));
  if (known) return known;
  const videos = await list(viewer, 15, ask);
  if (at(videos) || videos.length < newest) return at(videos);
  const key = viewer + ' ' + id;
  const kept = singles.get(key);
  if (kept && Date.now() - kept.at < 60_000) return kept.video;
  const video = oneVideo(viewer, id, ask);
  singles.set(key, { at: Date.now(), video });
  video.catch(() => singles.delete(key));
  return video;
}
