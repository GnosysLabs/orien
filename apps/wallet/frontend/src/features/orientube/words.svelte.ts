// Titles and descriptions in the reader's own language. The Market translates
// each once and keeps it. Every card and page shares what was read here.
import { untrack } from 'svelte';
import type { CommunityClient } from '../../services/community.ts';
import { direct, type Market } from '../orienverse/market.ts';

type Titled = { id: string; title: string };
type Answer = { translations?: Record<string, { title?: string | null; description?: string | null }>; bio?: string | null };

function saved() {
  try { return localStorage.getItem('translate') !== 'off'; } catch { return true; }
}

// By the words themselves, so an edited title is asked for again.
const slot = (lang: string, id: string, text: string) => lang + ' ' + id + ' ' + text;

export class Words {
  /** "Translate messages" in Settings: the same switch as Community's and Messages'. */
  on = $state(saved());
  private known = $state<Record<string, string | null>>({});
  private asked = new Map<string, number>();
  private queue: { viewer: number; lang: string; video: Titled }[] = [];
  private timer?: ReturnType<typeof setTimeout>;
  // A Market from before this existed answers without translations: leave it be for a while.
  private until = 0;
  private ask: Market;
  constructor(ask: Market = direct) { this.ask = ask; }

  /** The account's choice, or this computer's when it can't be read. */
  async load(viewer: number, community?: CommunityClient) {
    this.on = saved();
    try { if (community) this.on = (await community.request(viewer, { kind: 'preference' })).on; } catch { /* Keep this computer's. */ }
  }

  async set(on: boolean, viewer: number, community?: CommunityClient) {
    if (community) await community.request(viewer, { kind: 'set_translation', on });
    this.on = on;
    try { localStorage.setItem('translate', on ? 'on' : 'off'); } catch { /* Optional */ }
  }

  /** The translation, if there is one and it's wanted. */
  of(lang: string, id: string, text?: string) {
    return this.on && text ? this.known[slot(lang, id, text)] || undefined : undefined;
  }

  title(lang: string, video: Titled) { return this.of(lang, video.id, video.title) ?? video.title; }

  private due(name: string) {
    if (name in this.known || Date.now() - (this.asked.get(name) ?? 0) < 60_000) return false;
    this.asked.set(name, Date.now());
    return true;
  }

  private async read(viewer: number, lang: string, ids: string[], more = {}): Promise<Answer> {
    if (Date.now() < this.until) return {};
    try {
      const answer: Answer = await this.ask('POST', '/orientube/feed', { viewer, translate: { lang, ids, ...more } });
      if (!answer?.translations) this.until = Date.now() + 600_000;
      return answer ?? {};
    } catch { return {}; /* The original stays readable. */ }
  }

  /** Asks for these titles, together with whatever else is drawn at the same time. */
  want(viewer: number, lang: string, videos: Titled[]) {
    untrack(() => {
      if (!this.on) return;
      for (const video of videos) if (this.due(slot(lang, video.id, video.title))) this.queue.push({ viewer, lang, video });
      if (this.queue.length) this.timer ??= setTimeout(() => { this.timer = undefined; void this.flush(); }, 50);
    });
  }

  private async flush() {
    while (this.queue.length) {
      const { viewer, lang } = this.queue[0]!;
      const batch = this.queue.filter(q => q.viewer === viewer && q.lang === lang).slice(0, 40);
      this.queue = this.queue.filter(q => !batch.includes(q));
      const { translations = {} } = await this.read(viewer, lang, [...new Set(batch.map(q => q.video.id))]);
      for (const { video } of batch) {
        const title = translations[video.id]?.title;
        if (title !== undefined) this.known[slot(lang, video.id, video.title)] = title;
      }
    }
  }

  async wantDescription(viewer: number, lang: string, id: string, text: string) {
    const name = slot(lang, id, text);
    if (!untrack(() => this.on && this.due(name))) return;
    const found = (await this.read(viewer, lang, [id], { descriptions: true })).translations?.[id]?.description;
    if (found !== undefined) this.known[name] = found;
  }

  async wantBio(viewer: number, lang: string, person: string, text: string) {
    const name = slot(lang, '@' + person, text);
    if (!untrack(() => this.on && this.due(name))) return;
    const { bio } = await this.read(viewer, lang, [], { bio: person });
    if (bio !== undefined) this.known[name] = bio;
  }
}

export const words = new Words();
