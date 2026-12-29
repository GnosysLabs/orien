// Dev harness: the real V1Crew (the phone's Crew screen) in a browser, with the
// sample community behind a fake market_call. Open /dev-shop/crew-phone.html:
//   ?crew=none    no crew yet, so Find a crew shows
//   ?crew=future  a new private crew of one, like a real account's first crew
//   &others=1     (with crew=future) the sample crews on the leaderboard too
import '../src/v1/v1-addons.css';
import '../src/v1/shop-base.css';
import { mount } from 'svelte';
import V1Crew from '../src/v1/V1Crew.svelte';
import { sampleCommunity } from '../src/preview/community.ts';
import type { CommunityRequest, CrewBoardRow, CrewList, CrewMember, CrewPage, CrewSummary } from '../src/services/community.ts';

const q = new URLSearchParams(location.search);
const mode = q.get('crew') || 'sample';
const community = sampleCommunity(() => 0, [], 'verified');
const ask = <T>(request: Record<string, unknown>) => community.request(1, request as unknown as CommunityRequest) as Promise<T>;

// ?crew=none: leave the sample crew once, then hide the "you left" wait it leaves behind.
let hideWait = mode === 'none';
if (mode === 'none') await ask({ kind: 'crew_leave' });

// ?crew=future: Future Billionaires, Level 1, one member of ten seats.
const now = Math.floor(Date.now() / 1000);
let inFuture = mode === 'future';
const future: CrewSummary = {
  id: 501, name: 'Future Billionaires', slug: 'future-billionaires', motto: '', emblem: 'dollar-sign', public: false, level: 1,
  tag: null, colour: 'green', animated: false, created: now - 2 * 86400, founder: 'rowan',
  members: 1, seats: 10, full: false, hours: 3, mined: '0', mining: 1, recruits: 0, goals_total: 3, staked: '31000', validators: 2,
  next_level: { level: 2, recruits: 3, goals: 5, left: 2, seats: 20 }, rank: 1, crews: 1, group: 7,
  faces: [{ id: 1, name: 'rowan' }],
};
const me: CrewMember = {
  id: 1, name: 'rowan', captain: true, founder: true, joined: future.created, invited_by: null,
  hours: 3, mined: '0', staked: '31000', validators: 2, mining: true, brought: 0, new_miner: null, you: true,
};
// As crews.rs counts them for one member: hours 25 each, stake 500 and 100 ORN each.
const futureGoals = (): NonNullable<CrewPage['goals']> => [
  { goal: 'recruit', done: 0, target: 1, met: null, rays: 50 },
  { goal: 'together', done: future.hours, target: 25 * future.members, met: null, rays: 40 },
  { goal: 'clock', done: 3, target: 24, met: null, rays: 20 },
  { goal: 'full_house', done: 1, target: future.members, met: null, rays: 30 },
  { goal: 'stake_hold', holders: 1, done: 31000, target: 500 * future.members, met: null, rays: 60 },
  { goal: 'stake_spread', done: 2, target: 2, split: [70, 30], balanced: false, open: 2, met: null, rays: 60 },
  { goal: 'stake_more', previous: 0, done: 0, target: 3, met: null, rays: 60 },
];
async function futurePage(): Promise<CrewPage> {
  // The week, Rays cap, emblems, colours and levels come from the sample page.
  const sample = await ask<CrewPage>({ kind: 'crew' });
  const { week, weekly_cap, emblems, colours, levels } = sample;
  const base = { week, weekly_cap, emblems, colours, levels, rays_week: 0 };
  if (!inFuture) return { ...base, crew: null, can_start: true, reason: null, wait: null };
  return {
    ...base, crew: { ...future }, captain: true, link: 'https://orien.network/c/future-billionaires?i=rowan', code: '9e4b2d17',
    goals: futureGoals(), members: [me], invites: [], active_hours: 3,
  };
}
async function futureList(term: string): Promise<CrewList> {
  const list = await ask<CrewList>({ kind: 'crews', term });
  const row: CrewBoardRow = { ...future, slug: null, rank: 1, goals_met: 0 };
  const others = q.has('others') ? (list.board ?? []).map((c, i) => ({ ...c, rank: i + 2 })) : [];
  const board = [row, ...others];
  // Private, so it isn't among the public crews; but it's yours.
  return { ...list, crews: q.has('others') ? list.crews : [], board, top: board.slice(0, 5),
    count: q.has('others') ? list.count + 1 : 1, yours: inFuture ? future.slug : null };
}

async function crewRead(kind: 'crew' | 'crews', rest: Record<string, unknown> = {}) {
  if (mode === 'future') return kind === 'crew' ? futurePage() : futureList(String(rest.term ?? ''));
  const result = await ask<CrewPage & CrewList>({ kind, ...rest });
  if (hideWait && kind === 'crew' && !result.crew) result.wait = null;
  return result;
}
async function crewWrite(kind: string, body: Record<string, unknown> = {}) {
  if (mode === 'future') {
    if (kind === 'crew_edit') {
      for (const [k, v] of Object.entries(body)) if (v !== null && v !== undefined) (future as Record<string, unknown>)[k] = v;
      return futurePage();
    }
    if (kind === 'crew_leave') { inFuture = false; return futurePage(); }
    if (kind === 'crew_member') return futurePage();
  }
  hideWait = false;
  const clean = Object.fromEntries(Object.entries(body).filter(([, v]) => v !== null));
  return ask({ kind, ...clean });
}

// crew-client.ts's routes, the other way round.
async function route(method: string, path: string, body: Record<string, unknown> | null) {
  const [where, query = ''] = path.split('?');
  const params = new URLSearchParams(query);
  if (method === 'GET' && where === '/me/crew') return crewRead('crew');
  if (method === 'GET' && where === '/crews') return crewRead('crews', { term: params.get('q') ?? '' });
  if (method === 'GET' && where!.startsWith('/crews/invite/')) return ask({ kind: 'crew_invite', code: where!.split('/').pop() });
  if (method === 'GET' && where === '/me/rays') return ask({ kind: 'rays' });
  if (method === 'POST' && where === '/crews') return crewWrite('crew_start', body ?? {});
  if (method === 'POST' && where === '/crews/join') return crewWrite('crew_join', body ?? {});
  if (method === 'PUT' && where === '/me/crew') return crewWrite('crew_edit', body ?? {});
  if (method === 'POST' && where === '/me/crew/leave') return crewWrite('crew_leave');
  if (where!.startsWith('/me/crew/members/')) {
    const id = Number(where!.split('/').pop());
    return crewWrite('crew_member', method === 'DELETE' ? { id, remove: true } : { id, captain: body?.captain });
  }
  throw 'unhandled ' + method + ' ' + path;
}

async function invoke<T>(name: string, args: Record<string, unknown> = {}): Promise<T> {
  switch (name) {
    case 'market_call': return await route(String(args.method), String(args.path), (args.body ?? null) as Record<string, unknown> | null) as T;
    case 'market_image': return '' as T;
    default: throw 'unhandled ' + name;
  }
}

const host = document.createElement('div');
host.className = 'orien v1-addon-host v1-crew-host';
host.setAttribute('data-no-i18n', '');
document.body.appendChild(host);
mount(V1Crew, {
  target: host,
  props: {
    language: q.get('lang') || 'en', viewer: 1, current: () => true, invoke: invoke as never,
    signIn: () => {}, close: () => console.log('close'),
  },
});
