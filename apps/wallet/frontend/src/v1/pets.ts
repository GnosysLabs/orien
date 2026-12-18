import type { Act, Action } from '../services/messages.ts';

// The same requests as the desktop Messages client, through the mobile
// Market session. Reads and writes are allowed separately in board.rs.
export function petActions(call: (method: string, path: string, body?: object) => Promise<any>): Act {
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
        return call('POST', '/pets/feed', { tz: a.tz, lang: a.lang });
      case 'petorder':
        return call('POST', '/pets/orders', {
          kind: a.item, meals: a.meals, from: a.from, seq: a.seq == null ? undefined : Number(a.seq), rays: a.rays || undefined, tz: a.tz,
        });
      case 'petpaid':
        return call('POST', '/pets/orders/' + a.id, {});
      case 'petforget':
        return a.id === undefined ? call('POST', '/pets/forget', {}) : call('DELETE', '/pets/facts/' + a.id);
      default:
        throw 'invalid';
    }
  };
}
