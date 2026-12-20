import { untrack } from 'svelte';
import type { CommunityClient } from '../../services/community.ts';
import { collections, type Collection } from './collections.ts';

const cacheKey = 'orien.collections.v1';
function valid(c: Collection) {
  return c && /^(1|c[0-9a-f]{16})$/.test(c.id) && typeof c.name === 'string' && typeof c.about === 'string'
    && Number.isSafeInteger(c.count) && c.count > 0 && c.count <= 999 && Number.isSafeInteger(c.opensAt)
    && Number.isInteger(c.limit) && c.limit > 0 && c.limit <= c.count
    && Array.isArray(c.covers) && c.covers.length === 3 && c.covers.every(n => Number.isInteger(n) && n >= 1 && n <= c.count)
    && Array.isArray(c.names) && (c.names.length === 0 || c.names.length === c.count) && c.names.every(name => typeof name === 'string');
}

// Only public metadata survives a restart. Never cache prices or the viewer's holdings.
function metadata(entries: Collection[]): Collection[] {
  return entries.map(({id, name, about, names, covers, count, limit, opensAt}) => ({id, name, about, names, covers, count, limit, opensAt}));
}
function fallback(): Collection[] {
  try {
    const saved = JSON.parse(localStorage.getItem(cacheKey) ?? '[]') as Collection[];
    if (Array.isArray(saved) && saved.length && saved.every(valid)) return metadata(saved);
  } catch { /* storage unavailable */ }
  return collections;
}

export const catalog = $state({entries: fallback(), offset: 0});
let account: number | null | undefined;
let updated = 0;
let pending: Promise<void> | undefined;
let generation = 0;

export function refreshCatalog(client?: CommunityClient, viewer?: number | null, force = false) {
  if (!client) return;
  if (account !== (viewer ?? null)) {
    account = viewer ?? null;
    updated = 0;
    pending = undefined;
    catalog.entries = untrack(() => metadata(catalog.entries));
  }
  if (pending || (!force && Date.now() - updated < 30_000)) return pending;
  const request = ++generation;
  const user = account;
  pending = Promise.resolve().then(() => client.request(user, {kind: 'collectable_catalog'})).then(answer => {
    if (request !== generation || !Number.isSafeInteger(answer.now) || !answer.collections.length || !answer.collections.every(valid)) return;
    updated = Date.now();
    catalog.offset = answer.now * 1000 - updated;
    catalog.entries = answer.collections;
    try { localStorage.setItem(cacheKey, JSON.stringify(metadata(answer.collections))); } catch { /* memory only */ }
  }).catch(() => { /* retain last known catalog when offline or connecting to an older Market */ })
    .finally(() => { if (request === generation) pending = undefined; });
  return pending;
}
