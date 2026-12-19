import { getContext, setContext } from 'svelte';

// Nesting, the Carnival Arena and an extra house ask Orien Network through the app's own
// `market_call`. The pages take that door from here, so the phone app can put its own in:
// the same request, under the guard every other request of its village goes through.

/** One request to Orien Network: its answer, or the reason it was refused as the app gives it. */
export type Market = (method: 'GET' | 'POST', path: string, body?: unknown) => Promise<any>;

const key = Symbol('market');

/** The app's own `market_call`. Outside the app (a browser preview) it rejects with 'unavailable'. */
export const direct: Market = (method, path, body) => {
  const invoke = (globalThis as { __TAURI__?: { core?: { invoke?: (cmd: string, args: object) => Promise<any> } } })
    .__TAURI__?.core?.invoke;
  return invoke ? invoke('market_call', { method, path, body: body ?? null }) : Promise.reject('unavailable');
};

/** The Orienverse sets the door while it mounts; every page it opens asks through it. */
export function setMarket(door: Market) { setContext(key, door); }

/** The door for this page. Call it while the component sets up. A page opened on its own gets the app's. */
export function market(): Market { return getContext<Market | undefined>(key) ?? direct; }
