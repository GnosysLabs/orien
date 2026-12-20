// Collectable clips are kept on the device after the first download, so they come
// from disk and memory from then on instead of from the network every time. If the
// download or the store is unavailable, the plain web address is used as before.

const store = 'collectables-v1';
const ready = new Map<string, string>();
const pending = new Map<string, Promise<string>>();

export const cachedClip = (url: string) => ready.has(url);

export async function readClip(url: string): Promise<Blob> {
  let cache: Cache | undefined;
  try {
    cache = await caches.open(store);
    const res = await cache.match(url);
    if (res) return await res.blob();
  } catch { /* Cache Storage may be disabled in the webview. */ }
  const fresh = await fetch(url, { mode: 'cors' });
  if (!fresh.ok) throw new Error('Clip unavailable');
  // A disk write must never gate the first frame.
  if (cache) void cache.put(url, fresh.clone()).catch(() => {});
  return fresh.blob();
}

async function fetchLocal(url: string): Promise<string> {
  try {
    const local = URL.createObjectURL(await readClip(url));
    ready.set(url, local);
    return local;
  } catch {
    return url;
  }
}

export function localClip(url: string): Promise<string> {
  const have = ready.get(url);
  if (have) return Promise.resolve(have);
  let wait = pending.get(url);
  if (!wait) {
    wait = fetchLocal(url).finally(() => pending.delete(url));
    pending.set(url, wait);
  }
  return wait;
}
