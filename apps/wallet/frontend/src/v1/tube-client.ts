// OrienTube's CommunityClient on the phone: creators' profiles, following and the
// translation switch, through the 1.x app's market_call (the routes of desktop's community.rs).
import type { CommunityClient, CommunityRequest, Results } from '../services/community.ts';
import { refusal } from './collectables-client.ts';
import type { Invoke } from './crew-client.ts';

const account = (id: number) => { if (!Number.isSafeInteger(id) || id < 1) throw 'invalid'; return id; };

function route(request: CommunityRequest): [string, string, unknown?] {
  switch (request.kind) {
    case 'board': return ['GET', '/community/board'];
    case 'profile': return ['GET', '/users/' + encodeURIComponent(request.name)];
    case 'social': return ['GET', '/community/people/' + account(request.id)];
    case 'list': return ['GET', `/community/people/${account(request.id)}/${request.which === 'following' ? 'following' : 'followers'}`];
    case 'follow': return [request.on ? 'POST' : 'DELETE', `/community/people/${account(request.id)}/follow`, {}];
    case 'preference': return ['GET', '/translation'];
    case 'set_translation': return ['POST', '/translation', { on: request.on }];
    default: throw 'unavailable';
  }
}

export function tubeClient({ invoke, viewer, current }: { invoke: Invoke; viewer: number; current: () => boolean }): CommunityClient {
  const guard = () => { if (!current()) throw 'account-changed'; };
  return {
    async picture(name) {
      guard();
      const data = await invoke<string | null>('market_image', { name });
      guard();
      return data ?? '';
    },
    async request<R extends CommunityRequest>(user: number | null, request: R): Promise<Results[R['kind']]> {
      guard();
      if (user !== null && user !== viewer) throw 'account-changed';
      const [method, path, body] = route(request);
      let result: Results[R['kind']];
      try { result = await invoke<Results[R['kind']]>('market_call', { method, path, body: body ?? null }); }
      catch (e) { throw refusal(e); }
      guard();
      // Tips are sent from the person's own profile on the phone, so no address is needed here.
      if (request.kind === 'profile' && result) return { ...result, wallets: [] };
      return result;
    },
  };
}
