import { readPoster } from './posters.ts';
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
function reviewEntry(draft: Draft, posters: Record<number, string>, viewer: number, load: NonNullable<CommunityClient['draftMedia']>): Review {
  let last: { n: number; data: Promise<ArrayBuffer | number[]> } | undefined;
  return { ...draft, posters, read(n, file) {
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

// Keep only cover data across visits, never readers bound to an old phone
// screen, video files, or a private copy in localStorage.
type Banner = { draft: Draft; posters: Record<number, string> };
let shelf = $state.raw<{ viewer: number; banners: Banner[] }>();
// A phone page stops accepting replies when closed. Use the signed-in
// session for banner requests that are allowed to finish across navigation.
let session: { viewer: number; client: CommunityClient } | undefined;
let reviewing: number | undefined;
let warming = $state<number>();

export function clearBanners() {
  generation++;
  session = undefined;
  pending = undefined;
  reviewing = undefined;
  warming = undefined;
  shelf = undefined;
  updated = 0;
}

export function warmBanners(client: CommunityClient, viewer: number) {
  session = { viewer, client };
  warming = viewer;
  void refreshCatalog(client, viewer, true, true);
}

export function preparingBanners(viewer?: number | null) {
  return !!viewer && warming === viewer && shelf?.viewer !== viewer;
}

export function reviewsFor(client?: CommunityClient, viewer?: number | null): Review[] {
  const read = client?.draftMedia;
  if (!read || !viewer || shelf?.viewer !== viewer) return [];
  return shelf.banners.map(({ draft, posters }) => reviewEntry(draft, posters, viewer, read));
}

async function prepareBanner(draft: Draft, viewer: number, read: NonNullable<CommunityClient['draftMedia']>, previous?: Banner) {
  const covers = [...new Set(draft.covers.filter(n => draft.ready.includes(n)))];
  if (previous && previous.draft.revision === draft.revision && covers.every(n => previous.posters[n])) return previous;
  const posters: Record<number, string> = {};
  const item = reviewEntry(draft, posters, viewer, read);
  await Promise.all(covers.map(async n => {
    const src = await readPoster(item, n, 'still.jpg');
    if (src) posters[n] = src;
  }));
  return { draft, posters };
}

export function refreshCatalog(client?: CommunityClient, viewer?: number | null, force = false, review = false) {
  if (!client) return;
  if (account !== (viewer ?? null)) {
    account = viewer ?? null;
    if (session?.viewer !== account) session = undefined;
    updated = 0;
    pending = undefined;
    reviewing = undefined;
    shelf = undefined;
    if (untrack(() => warming) !== account) warming = undefined;
    catalog.entries = untrack(() => metadata(catalog.entries));
  }
  const user = account;
  const source = review && session && session.viewer === user ? session.client : client;
  const read = source.draftMedia;
  const includeDrafts = !!(review && read && user);
  // Join a warmup already in progress. An in-flight public profile lookup
  // cannot provide private banners and may be superseded by a gallery load.
  if (pending && (!includeDrafts || reviewing === user)) return pending;
  if (!force && Date.now() - updated < 30_000) return;
  const request = ++generation;
  reviewing = includeDrafts && user ? user : undefined;
  pending = Promise.resolve().then(() => source.request(user, {kind: 'collectable_catalog', review: includeDrafts})).then(async answer => {
    if (request !== generation || !Number.isSafeInteger(answer.now) || !answer.collections.length || !answer.collections.every(valid)) return;
    updated = Date.now();
    catalog.offset = answer.now * 1000 - updated;
    catalog.entries = answer.collections;
    try { localStorage.setItem(cacheKey, JSON.stringify(metadata(answer.collections))); } catch { /* memory only */ }
    if (!includeDrafts || !user || !read) return;
    const previous = shelf?.viewer === user ? shelf.banners : [];
    const drafts = user === answer.reviewer && Array.isArray(answer.drafts)
      ? answer.drafts.filter(d => valid(d) && d.names.length && Number.isSafeInteger(d.revision)
        && Array.isArray(d.ready) && d.ready.every(n => Number.isInteger(n) && n >= 1 && n <= d.count))
      : [];
    const banners = await Promise.all(drafts.map(d => prepareBanner(d, user, read, previous.find(p => p.draft.id === d.id))));
    if (request !== generation) return;
    if (shelf?.viewer !== user || previous.length !== banners.length || banners.some((b, i) => b !== previous[i])) {
      shelf = { viewer: user, banners };
    }
  }).catch(() => {
    if (request === generation && includeDrafts) shelf = undefined;
  }).finally(() => {
    if (request === generation) {
      pending = undefined;
      reviewing = undefined;
      warming = undefined;
    }
  });
  return pending;
}
