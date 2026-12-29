import type { CommunityRequest, CrewGoal, CrewInviteRow, CrewList, CrewMember, CrewPage, CrewSummary, Person } from '../services/community.ts';

// A sample crew for the preview: Night Shift, Level 2, mid-week.
export function sampleCrews(me: Person, people: Person[], now: number) {
  const day = Math.floor(now / 86400);
  const week = Math.floor((day + 3) / 7);
  const starts = (week * 7 - 3) * 86400;
  const ends = starts + 7 * 86400;
  const emblems = ['moon', 'flame', 'zap', 'pickaxe', 'gem', 'mountain', 'rocket', 'star', 'sun', 'waves', 'leaf', 'crown', 'shield', 'anchor', 'cpu', 'atom'];
  const colours = ['violet', 'blue', 'teal', 'green', 'amber', 'orange', 'rose', 'pearl'];
  const levels = [{ recruits: 0, goals: 0, seats: 10 }, { recruits: 5, goals: 5, seats: 20 }, { recruits: 15, goals: 15, seats: 30 }, { recruits: 40, goals: 40, seats: 50 }];
  let joined: string | null = 'night-shift';
  let leftUntil = 0;

  const goals: CrewGoal[] = [
    { goal: 'recruit', done: 1, target: 1, met: starts + 86400, rays: 50, earned: 50, bonus: { goal: 'recruit', done: 1, target: 3, met: null, rays: 100 } },
    { goal: 'together', done: 141, target: 225, met: null, rays: 40 },
    { goal: 'clock', done: 10, target: 24, day: day * 86400, best: 18, slots: Array.from({length:24}, (_,i) => i >= 12 ? 'future' : i === 3 || i === 6 ? 'missed' : 'covered'), met: null, rays: 20 },
    { goal: 'full_house', done: 7, target: 8, confirmed: 5, met: null, rays: 30 },
    { goal: 'stake_hold', holders: 4, done: 3860, target: 4500, met: null, rays: 60 },
    { goal: 'stake_spread', done: 2, target: 2, split: [70, 30], balanced: false, open: 2, met: null, rays: 60,
      validator_stakes: [
        { address: 'a'.repeat(64), name: 'North Star', held: '2702', current: '3762' },
        { address: 'b'.repeat(64), name: 'Aurora', held: '1158', current: '1158', extra_orn: 723 },
      ] },
    { goal: 'stake_more', previous: 8, confirmed: 4, done: 6, target: 7, bonus: { goal: 'stake_more', done: 2, target: 3, previous: 3, met: null, rays: 150 }, met: null, rays: 60 },
  ];
  const face = (p: Person) => ({ id: p.id, name: p.name, picture: p.picture, look: p.look });
  let ids = 0;
  const crew = (name: string, slug: string, emblem: string, o: Partial<CrewSummary>): CrewSummary => ({
    id: ++ids, name, slug, motto: '', emblem, public: true, level: 1, tag: null, colour: null, animated: false,
    created: now - 40 * 86400, founder: people[0]!.name, members: 6, seats: 10, full: false, hours: 120,
    mined: '2400', mining: 2, recruits: 1, goals_total: 3, staked: '1800', validators: 2, next_level: { level: 2, recruits: 3, goals: 5, left: 2, seats: 20 }, ...o,
  });
  const list = [
    crew('Night Shift', 'night-shift', 'moon', { motto: 'We mine while you sleep', level: 2, tag: 'NIGHT', colour: 'violet', members: 9, seats: 20,
      hours: 141, mined: '6120', mining: 4, recruits: 6, goals_total: 11, staked: '4920', validators: 2, rank: 2, crews: 37, founder: 'mira', group: 2,
      next_level: { level: 3, recruits: 10, goals: 15, left: 4, seats: 30 }, faces: people.slice(0, 5).map(face) }),
    crew('Hashbrowns', 'hashbrowns', 'flame', { motto: 'Breakfast of miners', level: 3, tag: 'HASH', colour: 'orange', members: 24, seats: 30,
      hours: 388, mined: '15800', mining: 11, recruits: 14, goals_total: 27, staked: '13650', validators: 4, rank: 1, founder: 'alex_m', next_level: { level: 4, recruits: 27, goals: 40, left: 13, seats: 50 } }),
    crew('Lagos Rigs', 'lagos-rigs', 'zap', { motto: 'Naija no dey carry last', members: 10, seats: 10, full: true, hours: 96, mined: '3900', staked: '5200', validators: 3, rank: 3, founder: 'jonah' }),
    crew('Quiet Hours', 'quiet-hours', 'leaf', { members: 4, hours: 52, mined: '1700', staked: '650', validators: 1, mining: 1, recruits: 0, rank: 6, founder: 'lena' }),
    crew('Block Party', 'block-party', 'rocket', { motto: 'Every checkpoint is a party', members: 7, hours: 71, mined: '2900', staked: '2300', rank: 4, founder: 'river' }),
  ];
  const ours = list[0]!;
  const hours = [31, 24, 22, 19, 17, 12, 9, 5, 2];
  const staked = [1250, 900, 760, 600, 520, 410, 300, 180, 0];
  const backed = [2, 1, 2, 1, 1, 1, 1, 1, 0];
  const crowd = [me, ...people].slice(0, 9);
  const members: CrewMember[] = crowd.map((p, i) => ({
    ...face(p), captain: i <= 1, founder: p.name === 'mira', joined: now - (40 - i * 4) * 86400,
    invited_by: i > 2 ? crowd[i % 3]!.name : null, hours: hours[i]!, mined: String(hours[i]! * 42),
    staked: String(staked[i]!), validators: backed[i]!,
    mining: i % 2 === 0, brought: i === 0 ? 2 : i === 1 ? 3 : 0, new_miner: i >= 7 ? 'counted' : null, you: p.id === me.id,
  }));
  const invites: CrewInviteRow[] = [
    { id: 41, name: 'kofi.a', joined: now - 3 * 86400, status: 'counted', earned: 50, counted: now - 86400, hours: 11, needs: 10, until: now + 4 * 86400 },
    { id: 42, name: 'sana', joined: now - 86400, status: 'mining', stake_hours: 18, counted: null, hours: 6, needs: 10, until: now + 6 * 86400 },
    { id: 43, name: 'dmitri', joined: now - 9 * 86400, status: 'expired', counted: null, hours: 4, needs: 10, until: now - 2 * 86400 },
  ];
  const base = () => ({ week: { starts, ends }, rays_week: 50, weekly_cap: 700, emblems, colours, levels });
  function page(): CrewPage {
    if (!joined) return { ...base(), crew: null, can_start: true, reason: null, wait: leftUntil > now ? { crew: 'Night Shift', until: leftUntil } : null };
    const c = list.find(c => c.slug === joined)!;
    if (c !== ours) return { ...base(), crew: { ...c, members: c.members + 1 }, captain: false, link: 'https://orien.network/c/' + c.slug + '?i=' + me.name,
      code: 'a1b2c3d4', goals: goals.map(g => ({ ...g, done: 0, met: null })), members: members.slice(0, 1), invites: [], active_hours: 3 };
    return { ...base(), crew: ours, captain: true, link: 'https://orien.network/c/night-shift?i=rowan', code: '5f3a9c21',
      goals, members, invites, active_hours: 3 };
  }
  return function crews(r: CommunityRequest): unknown {
    switch (r.kind) {
      case 'crew': return page();
      case 'crews': {
        const q = r.term.trim().toLowerCase();
        const crews: CrewList = { crews: list.filter(c => c.public && (!q || c.name.toLowerCase().includes(q))).sort((a, b) => (a.rank ?? 99) - (b.rank ?? 99)), top: [], count: list.length, yours: joined };
        const all = [...list, crew('Owl Parliament', 'owl-parliament', 'bird', { public: false, colour: 'teal', level: 2, members: 14, seats: 20, hours: 233, mined: '9400', staked: '8100', validators: 3, mining: 6 })]
          .sort((a, b) => b.hours - a.hours);
        crews.board = all.map((c, i) => ({ ...c, slug: c.public ? c.slug : null, rank: i + 1, goals_met: [3, 2, 1, 1, 0, 0][i] ?? 0 }));
        crews.participation = crews.board.map((c,i) => ({ ...c, active: Math.max(1,c.members-i) }))
          .sort((a,b) => b.active/b.members - a.active/a.members).map((c,i) => ({ ...c, rank:i+1 }));
        crews.top = crews.board.slice(0, 5);
        return crews;
      }
      case 'crew_invite': {
        const other = r.code === '7c1e9a04';
        return { ...(other ? list[1]! : ours), inviter: face(people[other ? 1 : 0]!), code: r.code, recruit_hours: 10, window_hours: 12 };
      }
      case 'crew_start': {
        list.unshift(crew(r.name, r.name.toLowerCase().replace(/[^a-z0-9]+/g, '-'), r.emblem, { motto: r.motto, colour: r.colour ?? null, public: r.public, members: 0, hours: 0, mined: '0', staked: '0', validators: 0, mining: 0, recruits: 0, founder: me.name }));
        joined = list[0]!.slug;
        return page();
      }
      case 'crew_join': {
        const c = r.crew ? list.find(c => c.slug === r.crew) : r.code === '7c1e9a04' ? list[1] : ours;
        if (!c) throw 'crew-link';
        if (c.full) throw 'crew-full';
        joined = c.slug;
        return page();
      }
      case 'crew_edit': Object.assign(ours, Object.fromEntries(Object.entries(r).filter(([k]) => k !== 'kind'))); return page();
      case 'crew_leave': joined = null; leftUntil = now + 7 * 86400; return page();
      case 'crew_member': return page();
    }
    return undefined;
  };
}
