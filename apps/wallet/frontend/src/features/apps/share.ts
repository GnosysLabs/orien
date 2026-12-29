import { asset, type AppsClient, type Listing } from '../../services/apps.ts';
import type { Market } from '../orienverse/market.ts';

// A mini app shared in a chat or Community: a link on the last line, drawn as a card. The card
// shows the app as Discover lists it now. Nothing it shows or opens comes from the message,
// which anyone can type.
export type SharedApp = { app: string; url: string; caption: string;
  /** The message also names the app in words, for wallets that can't draw the card. */ line: boolean };

// An id as the Market allows it (crates/market/src/apps.rs, `valid_id`).
const link = /(?:^|\n)(https:\/\/orien\.network\/community\/\?app=([a-z0-9][a-z0-9-]{1,38}[a-z0-9]))$/;
const words = /(?:^|\n)[^\n]{1,30}, an app in Orien Wallet$/u;
export const appLink = (id: string) => 'https://orien.network/community/?app=' + id;

/** What wallets from before the card show with the link, in English like the rest of what they don't know. */
export const appLine = (name: string) => name.replace(/\s+/g, ' ').trim() + ', an app in Orien Wallet';

/** The app a post or message shares: only an exact link on its last line counts. */
export function sharedApp(body?: string | null): SharedApp | undefined {
  const match = link.exec(body ?? '');
  if (!body || !match) return;
  const said = body.slice(0, match.index).trimEnd();
  const line = words.exec(said);
  return { app: match[2]!, url: match[1]!, line: !!line, caption: line ? said.slice(0, line.index).trimEnd() : said };
}

/** Where a card reads Discover: the Apps page's own requests, or the Market where there is no Apps page. */
export type AppSource = Pick<AppsClient, 'discover' | 'words' | 'artwork'>;
export const marketApps = (ask: Market): AppSource => ({
  async discover() {
    const answer = await ask('GET', '/apps');
    if (!Array.isArray(answer?.apps)) throw 'unavailable';
    return answer.apps;
  },
  words: (lang, ids, about) => ask('POST', '/app-translations', { lang, ids, about: about ?? null }),
  async artwork(path) {
    const found = asset(path);
    if (!found) throw 'unavailable';
    return found.url;
  },
});

// Discover is the same for everyone, so every card shares one read of it for five minutes.
let kept: { at: number; apps: Promise<Listing[]> } | undefined;
function catalog(source: AppSource, seconds: number) {
  if (kept && Date.now() - kept.at < seconds * 1000) return kept.apps;
  const entry = kept = { at: Date.now(), apps: source.discover() };
  // A failed read is tried again by the next card drawn.
  entry.apps.catch(() => { if (kept === entry) kept = undefined; });
  return entry.apps;
}

/** The app as Discover lists it, or undefined if it isn't there. Rejects when Discover can't be read. */
export async function findApp(source: AppSource, id: string): Promise<Listing | undefined> {
  const known = (await catalog(source, 300)).find(app => app.id === id);
  // It may have been published since Discover was read.
  return known ?? (await catalog(source, 15)).find(app => app.id === id);
}

const spoken = new Map<string, Promise<string | undefined>>();
/** What its maker says about it, in `lang`. Undefined: already in that language, or not translated just now. */
export function describe(source: AppSource, lang: string, app: Pick<Listing, 'id' | 'description'>): Promise<string | undefined> {
  try { if (localStorage.getItem('translate') === 'off') return Promise.resolve(undefined); } catch { /* On, as in Discover. */ }
  const key = lang + ' ' + app.id + ' ' + app.description;
  let said = spoken.get(key);
  if (!said) {
    said = source.words(lang, [app.id]).then(answer => {
      const found = answer?.descriptions?.[app.id];
      if (found === undefined) spoken.delete(key);
      return found || undefined;
    }, () => { spoken.delete(key); return undefined; });
    spoken.set(key, said);
  }
  return said;
}
