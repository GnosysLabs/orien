import type { Gif } from './messages.ts';

type Page = { gifs: Gif[]; next: number | null };
const lifetime = 5 * 60_000;
const maxImages = 96;
const maxChars = 16 * 1024 * 1024; // Native previews are base64 data URLs.

// Owned by the current Network account in one unlocked workspace. Only trending
// pages survive a completed request. Typed searches are never saved.
export class GifCache {
  private trending = new Map<number, Page>();
  private expires = 0;
  private requests = new Map<string, Promise<Page>>();
  private pending = new Map<string, Promise<string>>();
  private images = new Map<string, string>();
  private chars = 0;

  // Messages and Community reject pending lists when their views unmount.
  // A new view can still use finished pages and native image downloads.
  leaveView() {
    this.requests = new Map();
  }

  page(term: string, page: number, load: () => Promise<Page>): Promise<Page> {
    const requests = this.requests;
    const key = page + ':' + term;
    const pending = requests.get(key);
    if (pending) return pending;
    if (!term && Date.now() >= this.expires) this.trending.clear();
    const known = !term && this.trending.get(page);
    if (known) return Promise.resolve(known);

    const request = load().then(result => {
      if (requests === this.requests && !term && page <= 5 && result.gifs.length) {
        if (page === 1) this.expires = Date.now() + lifetime;
        this.trending.set(page, result);
      }
      return result;
    }).finally(() => requests.delete(key));
    requests.set(key, request);
    return request;
  }

  // Keep downloads separate from the bounded LRU so eviction can never
  // start a duplicate request while the first one is still in flight.
  cachedImage(url: string) {
    const known = this.images.get(url);
    if (known) {
      this.images.delete(url);
      this.images.set(url, known);
      return Promise.resolve(known);
    }
    return this.pending.get(url);
  }

  image(url: string, load: () => Promise<string>): Promise<string> {
    const cached = this.cachedImage(url);
    if (cached) return cached;
    const request = load().then(src => {
      if (!src || src.length > maxChars) return src;
      this.images.set(url, src);
      this.chars += src.length;
      while (this.images.size > maxImages || this.chars > maxChars) {
        const [oldest, data] = this.images.entries().next().value!;
        this.images.delete(oldest);
        this.chars -= data.length;
      }
      return src;
    }).finally(() => this.pending.delete(url));
    this.pending.set(url, request);
    return request;
  }
}
