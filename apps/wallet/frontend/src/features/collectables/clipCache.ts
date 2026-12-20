// Collectable clips are kept on the device after the first download, so they come
// from disk and memory from then on instead of from the network every time. If the
// download or the store is unavailable, the plain web address is used as before.

const store = 'collectables-v1';
const ready = new Map<string, string>();
const pending = new Map<string, Promise<string>>();

async function fetchLocal(url: string): Promise<string> {
  try {
    const cache = await caches.open(store);
    let res = await cache.match(url);
    if (!res) {
      const fresh = await fetch(url, { mode: 'cors' });
      if (!fresh.ok) return url;
      await cache.put(url, fresh.clone());
      res = fresh;
    }
    const local = URL.createObjectURL(await res.blob());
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
