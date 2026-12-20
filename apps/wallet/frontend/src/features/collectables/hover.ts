import { clipUrl, thumbUrl, type Review } from './collections.ts';
import { cachedClip, localClip, readClip } from './clipCache.ts';

// Both encodes span the entire piece. Keep the smaller file only while its
// tile is visible. A hover can join a warmup or go ahead of the queue.
export function hoverSources(collection: string, n: number, draft?: Review) {
  const full = clipUrl(collection, n);
  let small: Promise<Blob | string> | undefined;
  async function read(large: boolean) {
    if (!draft) return large ? localClip(full) : readClip(thumbUrl(collection, n));
    const bytes = await draft.read(n, large ? 'large.mp4' : 'small.mp4');
    return new Blob([bytes instanceof ArrayBuffer ? bytes : new Uint8Array(bytes)], { type: 'video/mp4' });
  }
  const cached = () => !draft && cachedClip(full);
  const quick = () => small ??= read(false).catch(error => { small = undefined; throw error; });
  async function start() {
    // Prefer an already cached full clip. On a cold hover, choose the first
    // complete encode once. A later hover or the viewer can use the large one.
    if (cached()) return localClip(full);
    const sharp = read(true);
    const preview = new Promise<void>(resolve => setTimeout(resolve, 35)).then(quick);
    return Promise.any([sharp, preview]);
  }
  return { start, quick, cached };
}

const waiting = new Set<() => Promise<void>>();
let running = 0;
function pump() {
  while (running < 2 && waiting.size) {
    const next = waiting.values().next().value!;
    waiting.delete(next);
    running++;
    void next().finally(() => { running--; pump(); });
  }
}

export function warmHover(source: ReturnType<typeof hoverSources>) {
  const run = async () => {
    if (source.cached()) return;
    try { await source.quick(); } catch { /* A hover can retry. */ }
  };
  // Let stills load first and skip tiles passing by during a scroll.
  const timer = setTimeout(() => { waiting.add(run); pump(); }, 250);
  return () => { clearTimeout(timer); waiting.delete(run); };
}
