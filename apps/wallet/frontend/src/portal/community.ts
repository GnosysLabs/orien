import type { CommunityClient, CommunityRequest } from '../services/community.ts';
import type { Source } from '../features/nexus/live.svelte.ts';
import { check, guard } from './guard.ts';
import { ask, forget, get, klipy, open, picture, pictureUrl, post, put, query, remove, same } from './network.ts';

// What `community_request` does in the app (src-tauri/src/community.rs), asked from the page.

type Item = { id?: number | string; slug?: string; file?: Record<string, Record<string, { url?: string; width?: number; height?: number }>> };
// KLIPY wants its searches made from the person's own device; it gets no sign-in.
export async function gifs(term: string, page: number) {
  if (term) check(term, 100);
  const access = await get('community/gifs/key');
  if (!/^[\w-]+$/.test(access.key ?? '')) throw 'unavailable';
  let answer: any;
  try {
    const response = await fetch(`https://api.klipy.com/api/v1/${access.key}/gifs/${term ? 'search' : 'trending'}?` + query({
      page, per_page: 24, customer_id: access.customer_id ?? '', content_filter: 'high', q: term || undefined }),
    { credentials: 'omit', referrerPolicy: 'origin' });
    if (!response.ok) throw response.status === 429 ? 'slow-down' : 'unavailable';
    answer = await response.json();
  } catch (error) { throw error === 'slow-down' ? error : 'unavailable'; }
  const list: Item[] | undefined = answer.data?.data;
  if (!Array.isArray(list)) throw 'unavailable';
  const gifs = list.flatMap(item => {
    const pick = (size: string) => ['webp', 'gif'].map(kind => item.file?.[size]?.[kind]).find(file => klipy(file?.url));
    const file = pick('md') ?? pick('hd');
    const id = item.id ?? item.slug;
    return file && id !== undefined
      ? [{ id: String(id), url: file.url!, preview: (pick('sm') ?? file).url!, width: file.width!, height: file.height! }] : [];
  });
  return { gifs, next: answer.data.has_next ?? answer.has_next ?? gifs.length >= 24 ? page + 1 : null };
}

async function outside(url: string) {
  try {
    const response = await fetch(url, { credentials: 'omit', referrerPolicy: 'no-referrer' });
    if (response.ok) return await response.json();
  } catch { /* Said below. */ }
  throw 'Source unavailable';
}

export async function source(from: Source): Promise<unknown> {
  switch (from.kind) {
    case 'ping': {
      const start = performance.now();
      const response = await fetch('/robots.txt', { cache: 'no-store' }).catch(() => undefined);
      if (!response?.ok) throw 'Source unavailable';
      return Math.round(performance.now() - start);
    }
    case 'places': return outside('https://geocoding-api.open-meteo.com/v1/search?' + query({ name: from.query.trim(), count: 8 }));
    case 'weather': return outside('https://api.open-meteo.com/v1/forecast?' + query({
      latitude: from.lat.toFixed(4), longitude: from.lon.toFixed(4), timezone: 'auto', timeformat: 'unixtime',
      current: 'temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m,is_day',
      minutely_15: 'precipitation', forecast_minutely_15: 10,
      hourly: 'temperature_2m,precipitation_probability,weather_code,is_day,wind_speed_10m,relative_humidity_2m',
      daily: 'temperature_2m_max,temperature_2m_min,weather_code,precipitation_probability_max,uv_index_max', forecast_days: 7 }));
    case 'quakes': {
      const { features } = await outside('https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/2.5_day.geojson');
      if (!Array.isArray(features)) throw 'Missing events';
      return features.slice(0, 500).map(({ properties: p, geometry }) =>
        ({ place: p.place, mag: p.mag, time: p.time, lat: geometry?.coordinates[1], lon: geometry?.coordinates[0] }));
    }
    // This computer's own monitor, and feeds whose sites don't let a web page read them.
    default: throw 'Not available in a browser';
  }
}

const mine = new Set<CommunityRequest['kind']>(['blocked', 'notices', 'rays', 'nexus_board', 'nexus_save', 'shop', 'gift_for', 'spotlight',
  'collectables', 'collectable_price', 'collectable_feature', 'preference', 'gifs', 'crew', 'seen', 'saw', 'buy', 'wear', 'spotlight_buy',
  'set_translation', 'upload', 'publish', 'delete', 'vote', 'react', 'repost', 'share', 'follow', 'block', 'report',
  'crew_start', 'crew_join', 'crew_edit', 'crew_leave', 'crew_member']);

export async function request(viewer: number | null, r: CommunityRequest): Promise<any> {
  switch (r.kind) {
    case 'open': return open(r.url);
    case 'nexus_read': return source(r.source);
    case 'board': return get('community/board');
    case 'nexus_articles': return get('articles');
    case 'nexus': return get('nexus?' + query({ markets: r.markets, news: r.news, directory: r.directory, first: r.cities[0], second: r.cities[1] }));
    case 'nexus_alert': return null;
    case 'sign_out': forget(); await post('signout').catch(error => { if (error !== 'signed-out') throw error; }); return null;
  }
  // Without this, a page left open could act as whoever signed in since.
  if (mine.has(r.kind)) await same(viewer);
  else if (viewer) await same(viewer, true);
  const text = (value: string | undefined, limit: number) => { if (value) check(value, limit); };
  switch (r.kind) {
    case 'feed': return get('community/feed?' + query({ only: r.only, kinds: 'swap,supply,validator,repost', before: r.before, at: r.at,
      skip: r.skip, mix: r.mix, tag: r.tag, about: r.about }).replaceAll('%2C', ','));
    case 'thread': return get('community/posts/' + r.id);
    case 'saw': return post('community/seen', { posts: r.ids });
    case 'tags': case 'suggested': return get('community/' + r.kind);
    case 'validators': return get('validators');
    case 'search': case 'members': check(r.term, 100); return get(`community/${r.kind}?` + query({ q: r.term }));
    case 'profile': return get('users/' + encodeURIComponent(r.name));
    case 'social': return get('community/people/' + r.id);
    case 'list': return get(`community/people/${r.id}/${r.which}`);
    case 'blocked': return get('me/blocked');
    case 'notices': return get('notices?room=1&reacts=1&mentions=1&social=1&videos=1');
    case 'seen': return post('notices/seen');
    case 'rays': return get('me/rays');
    case 'nexus_board': return get('me/nexus?layout=2');
    case 'nexus_save': return post('me/nexus?layout=2', { revision: r.revision, board: r.board });
    case 'shop': return get('me/shop');
    case 'gift_for': return get('me/shop/gift/' + r.id);
    case 'buy': return post('me/shop/buy', { item: r.item, to: r.to ?? null });
    case 'wear': return post('me/shop/wear', { slot: r.slot, item: r.item });
    case 'spotlight': return get('me/spotlight');
    case 'spotlight_buy': return post('me/spotlight', { post: r.post, hours: r.hours });
    case 'collectable_catalog': return get('collectables/catalog' + (r.review && viewer ? '?review=' + viewer : ''));
    case 'collectables': return get('collectables/' + encodeURIComponent(r.collection));
    case 'collectable_price': return post(`collectables/${encodeURIComponent(r.collection)}/${r.n}/price`, { orn: r.orn });
    case 'collectable_feature': return post('collectables/feature', { collection: r.collection, n: r.n });
    case 'preference': return get('translation');
    case 'set_translation': return post('translation', { on: r.on });
    case 'translate': return ask('community/translate', { method: 'POST', body: { lang: r.lang, ids: r.ids } });
    case 'gifs': return gifs(r.term, r.page);
    case 'upload': return ask('community/pictures', { method: 'POST', bytes: picture(r.data), write: true });
    case 'publish': {
      const { post: said } = r;
      if (said.body.trim() || said.quote || !(said.pictures?.length || said.gif)) check(said.body.trim(), 500);
      // The answers of a poll are read with the words above them, so a phrase can't be split between them.
      if (said.poll) guard([said.body, ...said.poll.options].join(' '));
      return post('community/posts', { ...said });
    }
    case 'delete': return remove('community/posts/' + r.id);
    case 'vote': return post(`community/posts/${r.id}/vote`, { option: r.option });
    case 'react': return post(`community/posts/${r.id}/react`, { emoji: r.emoji, ...(r.super ? { super: true } : {}) });
    case 'repost': return post(`community/posts/${r.id}/repost`);
    case 'share': text(r.body, 500); return post('room/messages', { post: r.id, body: r.body });
    case 'follow': return r.on ? post(`community/people/${r.id}/follow`) : remove(`community/people/${r.id}/follow`);
    case 'block': return post(`accounts/${r.id}/block`, { block: r.block });
    case 'report': check(r.reason.trim(), 1000); return post('reports', { kind: r.target, id: r.id, reason: r.reason });
    case 'crew': return get('me/crew');
    case 'crews': return get('crews?' + query({ q: r.term }));
    case 'crew_invite': if (!/^[0-9a-f]{8}$/i.test(r.code)) throw 'invalid'; return get('crews/invite/' + r.code);
    case 'crew_start': check(r.name, 24); text(r.motto, 80);
      return post('crews', { name: r.name, motto: r.motto, emblem: r.emblem, colour: r.colour ?? null, public: r.public });
    case 'crew_join': return post('crews/join', { code: r.code ?? null, crew: r.crew ?? null });
    case 'crew_edit': {
      const { kind: _, ...change } = r;
      text(change.name, 24); text(change.motto, 80); text(change.tag, 4);
      return put('me/crew', change);
    }
    case 'crew_leave': return post('me/crew/leave');
    case 'crew_member': return r.remove ? remove('me/crew/members/' + r.id) : put('me/crew/members/' + r.id, { captain: !!r.captain });
    // Tips and buying a collectable move ORN, which only the wallet can do; YouTube channels need the app too.
    default: throw 'unavailable';
  }
}

export const community: CommunityClient = { request, picture: pictureUrl };
