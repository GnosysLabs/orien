import type { NexusSession } from './session.svelte.ts';
export type Source =
  | { kind: 'quakes' | 'hacker' | 'ping' | 'system' }
  | { kind: 'rss'; url: string }
  | { kind: 'weather'; lat: number; lon: number }
  | { kind: 'places'; query: string };

type Entry = { data?: unknown; at: number; failed?: boolean; pending?: Promise<unknown> };
const cache = new WeakMap<NexusSession, Map<string, Entry>>();
export async function read<T>(session: NexusSession, source: Source): Promise<T> {
  if (!session.client) throw Error('Unavailable');
  return (await session.client.request(null, { kind: 'nexus_read', source })) as T;
}

// Share in-flight requests and retain forecasts across board/detail switches.
export function live<T>(
  owner: () => NexusSession,
  source: () => Source | undefined,
  interval: number,
  custom?: () => Promise<T>
) {
  let data = $state.raw<T>();
  let failed = $state(false);
  let attempt = $state(0);
  $effect(() => {
    const session = owner(),
      request = source();
    const force = attempt;
    failed = false;
    data = undefined;
    if (!request && !custom) return;
    const key = JSON.stringify(request ?? 'world');
    const entries = cache.get(session) ?? new Map<string, Entry>();
    cache.set(session, entries);
    if (entries.size > 64) entries.delete(entries.keys().next().value!);
    const entry: Entry = entries.get(key) ?? { at: 0 };
    entries.set(key, entry);
    data = entry.data as T | undefined;
    failed = !!entry.failed;
    let closed = false;
    async function refresh() {
      if (closed || document.hidden || Date.now() - entry.at < (entry.failed ? 60000 : interval)) return;
      try {
        entry.pending ??= (custom ? custom() : read<T>(session, request!))
          .then((value) => {
            entry.failed = false;
            entry.at = Date.now();
            return (entry.data = value);
          })
          .catch((error) => {
            entry.failed = true;
            entry.at = Date.now();
            throw error;
          })
          .finally(() => (entry.pending = undefined));
        const result = await entry.pending;
        if (!closed) {
          data = result as T;
          failed = false;
        }
      } catch {
        if (!closed) failed = true;
      }
    }
    if (force && entry.failed) entry.at = 0;
    void refresh();
    const timer = setInterval(refresh, Math.min(interval, 30000));
    document.addEventListener('visibilitychange', refresh);
    return () => {
      closed = true;
      clearInterval(timer);
      document.removeEventListener('visibilitychange', refresh);
    };
  });
  return {
    get data() {
      return data;
    },
    get failed() {
      return failed;
    },
    retry() {
      attempt++;
    },
  };
}

export function visible(node: HTMLElement, change: (value: boolean) => void) {
  let near = false;
  const update = () => change(near && !document.hidden);
  const observer = new IntersectionObserver((entries) => {
    near = !!entries[0]?.isIntersecting;
    update();
  });
  observer.observe(node);
  document.addEventListener('visibilitychange', update);
  return {
    destroy() {
      observer.disconnect();
      document.removeEventListener('visibilitychange', update);
    },
  };
}
