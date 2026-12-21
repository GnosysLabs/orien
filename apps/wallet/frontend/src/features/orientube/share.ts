import { direct, type Market } from '../orienverse/market.ts';

/** What a shared video's card shows. Playing it needs a separate grant from the Market. */
export type TubeVideo = { id: string; title: string; creator: string; poster: string | null; seconds: number | null; state: string };
export type SharedVideo = { video: string; url: string; caption: string };

// Apps that don't know this link, and the website, open Community from it.
// The video itself stays behind the wallet's sign-in: its id alone plays nothing.
const guid = '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}';
const link = new RegExp('(?:^|\\n)(https://orien\\.network/community/\\?video=(' + guid + '))$');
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
export function age(created: number) {
  const seconds = Date.now() / 1000 - created;
  if (seconds < 60) return 'Just now';
  const [n, unit] = seconds < 3600 ? [Math.floor(seconds / 60), 'minute']
    : seconds < 86400 ? [Math.floor(seconds / 3600), 'hour'] : [Math.floor(seconds / 86400), 'day'];
  return n + ' ' + unit + (n === 1 ? '' : 's') + ' ago';
}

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

/** One finished video as `viewer` sees it, or undefined if it's gone. Rejects when the list can't be read. */
export async function findVideo(viewer: number, id: string, ask: Market = direct): Promise<TubeVideo | undefined> {
  const at = (videos: TubeVideo[]) => videos.find(v => v.id === id && v.state === 'ready');
  // It may have been published since the list was read.
  return at(await list(viewer, 600, ask)) ?? at(await list(viewer, 15, ask));
}
