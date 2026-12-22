import { getContext, setContext } from 'svelte';
import { direct } from './network.ts';

// Stands in for features/orienverse/market.ts in the Portal (vite.config.ts): the same door, opened by
// the page itself instead of the app's `market_call`.
export type Market = (method: 'GET' | 'POST', path: string, body?: unknown) => Promise<any>;
const key = Symbol('market');
export { direct };
export function setMarket(door: Market) { setContext(key, door); }
export function market(): Market { return getContext<Market | undefined>(key) ?? direct; }
