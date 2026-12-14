// What people wear, as last seen in any answer that said so. Some answers
// name a person without their look (the chat list, notifications, group
// members); those borrow it from here, and redraw when it becomes known.
import { SvelteMap } from 'svelte/reactivity';
import type { Look } from '../../services/community.ts';

const byId = new SvelteMap<number, Look | null>();
const byName = new SvelteMap<string, Look | null>();

type Who = { id?: number | null; name?: string | null; look?: Look | null };

const same = (a: Look | null | undefined, b: Look | null | undefined) => {
  if (a === b) return true;
  if (!a || !b) return !a && !b;
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  for (const key of keys) if ((a as Record<string, unknown>)[key] !== (b as Record<string, unknown>)[key]) return false;
  return true;
};
const empty = (look: Look | null | undefined) => !look || !Object.values(look).some(Boolean);
function put<K>(map: SvelteMap<K, Look | null>, key: K, look: Look | null) {
  const value = empty(look) ? null : { ...look };
  if (!map.has(key) || !same(map.get(key), value)) map.set(key, value);
}

/** Remember someone's look. Only when their data says it (null: wears nothing). */
export function remember(who: Who | null | undefined) {
  if (!who || who.look === undefined) return;
  if (typeof who.id === 'number' && who.id > 0) put(byId, who.id, who.look);
  if (who.name) put(byName, who.name.toLowerCase(), who.look);
}

/** Remember every look in an answer: anyone with a name and a `look`, and a
 *  direct chat's `looks` by account id. Walks a bounded amount. */
export function harvest(value: unknown) {
  let budget = 4000;
  const walk = (node: unknown, depth: number) => {
    if (!node || typeof node !== 'object' || depth > 8 || --budget < 0) return;
    if (Array.isArray(node)) { for (const item of node) walk(item, depth + 1); return; }
    const record = node as Record<string, unknown>;
    if (typeof record.name === 'string' && 'look' in record && (record.look === null || typeof record.look === 'object')) remember(record as Who);
    // A chat list row: the other side is `with`, named `with_name`.
    if (typeof record.with === 'number' && typeof record.with_name === 'string' && 'with_look' in record
      && (record.with_look === null || typeof record.with_look === 'object'))
      remember({ id: record.with, name: record.with_name, look: record.with_look as Look | null });
    const looks = record.looks;
    if (looks && typeof looks === 'object' && !Array.isArray(looks))
      for (const [id, look] of Object.entries(looks)) if (/^\d+$/.test(id) && (look === null || typeof look === 'object')) put(byId, Number(id), look as Look | null);
    for (const [key, child] of Object.entries(record)) if (key !== 'look' && key !== 'looks' && child && typeof child === 'object') walk(child, depth + 1);
  };
  walk(value, 0);
  return value;
}

/** Someone's look: their own data's, else the last one seen for their id or name. */
export function lookOf(who: Who | string | null | undefined): Look | null | undefined {
  if (!who) return undefined;
  if (typeof who === 'string') return byName.get(who.toLowerCase());
  if (who.look !== undefined) return who.look;
  if (typeof who.id === 'number') { const look = byId.get(who.id); if (look !== undefined) return look; }
  return who.name ? byName.get(who.name.toLowerCase()) : undefined;
}

/** For tests: forget everything. */
export function forget() { byId.clear(); byName.clear(); }

const watched = new WeakMap<object, object>();
/** The same client, remembering the looks in every answer it gives. */
export function watching<T extends object>(client: T): T {
  let proxy = watched.get(client) as T | undefined;
  if (!proxy) {
    proxy = new Proxy(client, {
      get(target, key, receiver) {
        const value = Reflect.get(target, key, receiver);
        if (typeof value !== 'function') return value;
        return (...args: unknown[]) => {
          const result = value.apply(target, args);
          if (result instanceof Promise) void result.then(harvest, () => {});
          return result;
        };
      },
    });
    watched.set(client, proxy);
  }
  return proxy;
}
