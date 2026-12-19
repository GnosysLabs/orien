import type { Act, Action } from '../services/messages.ts';

// A write the phone couldn't hear back from may still have gone through, as
// the desktop app's "unconfirmed": the battle then reloads it from the Market.
const unheard = (error: unknown) => typeof error === 'string' && /can.t be reached|couldn.t do that just now/i.test(error);

// The same requests as the desktop Messages client, through the mobile
// Market session. Reads and writes are allowed separately in board.rs.
export function petActions(call: (method: string, path: string, body?: object) => Promise<any>): Act {
  const write = async (path: string, body: object) => {
    try { return await call('POST', path, body); }
    catch (error) { throw unheard(error) ? 'unconfirmed' : error; }
  };
  const id = (n: number) => {
    if (!Number.isSafeInteger(n) || n <= 0) throw 'invalid';
    return n;
  };
  return async (a: Action) => {
    switch (a.kind) {
      case 'pet':
        return call('GET', `/pets/me?tz=${a.tz}&open=${a.open}&lang=${encodeURIComponent(a.lang)}`);
      case 'pethistory':
        return call('GET', '/pets/messages' + (a.before ? '?before=' + a.before : ''));
      case 'petsay':
        return call('POST', '/pets/messages', { body: a.body, tz: a.tz, lang: a.lang });
      case 'petname':
        return call('POST', '/pets/name', { name: a.name, tz: a.tz, lang: a.lang });
      case 'petfeed':
        // The Orien in Messages, one at home (`id`), or everyone who can eat.
        if (a.id !== undefined && a.all) throw 'invalid';
        return call('POST', '/pets/feed', {
          tz: a.tz, lang: a.lang, ...(a.id !== undefined ? { id: id(a.id) } : a.all ? { all: true } : {}),
        });
      case 'petactive':
        return write('/pets/active', { id: id(a.id) });
      case 'petorder':
        return call('POST', '/pets/orders', { kind: a.item, meals: a.meals, rays: a.rays || undefined, tz: a.tz });
      case 'petforget':
        return a.id === undefined ? call('POST', '/pets/forget', {}) : call('DELETE', '/pets/facts/' + a.id);
      case 'petmemory':
        return call('POST', '/pets/memory', { memory: a.memory });
      // The adventure "Back Through the Checkpoints".
      case 'adventure':
        if (!Number.isInteger(a.tz) || a.tz < -840 || a.tz > 720) throw 'invalid';
        return call('GET', `/battle/adventure?tz=${a.tz}`);
      case 'battlestart':
        return write('/battle/start', {
          chapter: a.chapter, stage: a.stage, team: a.team.map(m => ({ id: id(m.id), borrowed: !!m.borrowed })),
        });
      case 'battleround':
        return write(`/battle/${id(a.id)}/round`, { round: a.round, picks: a.picks });
      case 'battleleave':
        return write(`/battle/${id(a.id)}/leave`, {});
      case 'battle':
        return call('GET', `/battle/${id(a.id)}`);
      default:
        throw 'invalid';
    }
  };
}
