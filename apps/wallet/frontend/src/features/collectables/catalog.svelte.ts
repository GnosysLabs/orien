import { untrack } from 'svelte';
import type { CommunityClient } from '../../services/community.ts';
import { collections, type Collection, type Draft, type Review } from './collections.ts';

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

// Reuse the last hover download when opening or revisiting a piece. Keep
// at most one video per reviewed collection, scoped to its private revision.
function reviewEntry(draft: Draft, viewer: number, load: NonNullable<CommunityClient['draftMedia']>): Review {
  let last: { n: number; data: Promise<ArrayBuffer | number[]> } | undefined;
  return { ...draft, read(n, file) {
    const video = file === 'large.mp4';
    if (video && last?.n === n) return last.data;
    // The native bridge checks the unlocked profile. Do not subscribe a
    // tile to balance refreshes and tear down its image mid-download.
    const data = untrack(() => load({ viewer, id: draft.id, revision: draft.revision, n, file }));
    if (video) {
      last = { n, data };
      void data.catch(() => { if (last?.data === data) last = undefined; });
    }
    return data;
  }};
}

export function refreshCatalog(client?: CommunityClient, viewer?: number | null, force = false,
  review?: (entries: Review[]) => void) {
  if (!client) return;
  if (account !== (viewer ?? null)) {
    account = viewer ?? null;
    updated = 0;
    pending = undefined;
    catalog.entries = untrack(() => metadata(catalog.entries));
  }
  // A profile lookup already in flight won't include the gallery's private results.
  if (!review && (pending || (!force && Date.now() - updated < 30_000))) return pending;
  const request = ++generation;
  const user = account;
  const read = client.draftMedia;
  const includeDrafts = !!(review && read && user);
  pending = Promise.resolve().then(() => client.request(user, {kind: 'collectable_catalog', review: includeDrafts})).then(answer => {
    if (request !== generation || !Number.isSafeInteger(answer.now) || !answer.collections.length || !answer.collections.every(valid)) return;
    updated = Date.now();
    catalog.offset = answer.now * 1000 - updated;
    catalog.entries = answer.collections;
    if (review) {
      const drafts = user && read && user === answer.reviewer && Array.isArray(answer.drafts)
        ? answer.drafts.filter(d => valid(d) && d.names.length && Number.isSafeInteger(d.revision)
          && Array.isArray(d.ready) && d.ready.every(n => Number.isInteger(n) && n >= 1 && n <= d.count))
          .map(d => reviewEntry(d, user, read))
        : [];
      review(drafts);
    }
    try { localStorage.setItem(cacheKey, JSON.stringify(metadata(answer.collections))); } catch { /* memory only */ }
  }).catch(() => {
    // Keep public entries offline. Private previews need a current signed-in session.
    if (request === generation) review?.([]);
  })
    .finally(() => { if (request === generation) pending = undefined; });
  return pending;
}
