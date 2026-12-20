// The Collectables page's CommunityClient on the phone: every request goes through
// the 1.x app's market_call, as the account the page opened for (the same routes as
// desktop's community.rs: collectables/<collection>, /<n>/price, /hold, /buy).
import type { CommunityClient, CommunityRequest, Results } from '../services/community.ts';
import type { Invoke } from './crew-client.ts';

/** The Market's own words become the sentences the page shows; failures to reach it
 *  become the codes the page retries on. */
function refusal(error: unknown): string {
  const said = String(error ?? '').replace(/[‘’]/g, "'").replace(/^Error: /, '');
  const reason = said.toLowerCase();
  if (/^signin:|sign in|signed-out/.test(reason)) return 'signed-out';
  if (reason === 'account-changed') return 'account-changed';
  if (reason.includes("can't be reached") || reason.includes("couldn't do that just now") || reason.includes("can't read")) return 'unavailable';
  return said || 'refused';
}

const word = (text: string) => /^[a-z0-9-]{1,32}$/.test(text);
const place = (n: number) => Number.isSafeInteger(n) && n >= 1 && n <= 999;

function route(request: CommunityRequest, user: number | null): [string, string, unknown?] {
  switch (request.kind) {
    case 'collectable_catalog': return ['GET', request.review && user ? '/collectables/catalog?review=' + user : '/collectables/catalog'];
    case 'collectables':
      if (!word(request.collection)) throw 'invalid';
      return ['GET', '/collectables/' + request.collection];
    case 'collectable_price':
      if (!word(request.collection) || !place(request.n)) throw 'invalid';
      return ['POST', `/collectables/${request.collection}/${request.n}/price`, { orn: request.orn }];
    case 'collectable_hold':
      if (!word(request.collection) || !place(request.n)) throw 'invalid';
      return ['POST', `/collectables/${request.collection}/${request.n}/hold`, {}];
    case 'collectable_buy':
      if (!word(request.collection) || !place(request.n) || !/^[0-9a-f]{64}$/i.test(request.from)) throw 'invalid';
      return ['POST', `/collectables/${request.collection}/${request.n}/buy`, { from: request.from, seq: request.seq }];
    case 'collectable_feature':
      if ((request.collection && !word(request.collection)) || (request.n != null && !place(request.n))) throw 'invalid';
      return ['POST', '/collectables/feature', { collection: request.collection, n: request.n }];
    default: throw 'unavailable';
  }
}

export function collectablesClient({ invoke, viewer, current, live = () => true }: {
  invoke: Invoke; viewer?: number | null; current: () => boolean; live?: () => boolean;
}): CommunityClient {
  const guard = () => { if (!live() || !current()) throw 'account-changed'; };
  return {
    async draftMedia(asset) {
      guard();
      if (!viewer || asset.viewer !== viewer) throw 'account-changed';
      const bytes = await invoke<ArrayBuffer | number[]>('collection_preview', { asset });
      guard();
      return bytes;
    },
    async picture(name) {
      guard();
      const data = await invoke<string | null>('market_image', { name });
      guard();
      return data ?? '';
    },
    async request<R extends CommunityRequest>(user: number | null, request: R): Promise<Results[R['kind']]> {
      guard();
      if (request.kind !== 'collectable_catalog' || request.review) {
        if (user === null || !viewer) throw 'signed-out';
        if (user !== viewer) throw 'account-changed';
      }
      const [method, path, body] = route(request, user);
      let result: Results[R['kind']];
      try { result = await invoke<Results[R['kind']]>('market_call', { method, path, body: body ?? null }); }
      catch (e) { throw refusal(e); }
      guard();
      return result;
    },
  };
}

/** The same two publishing routes as the phone's Community and Orien Group Chat composers. */
export function sendPiece(invoke: Invoke, current: () => boolean) {
  return async (destination: 'community' | 'room', body: string, clientId: string) => {
    if (!current()) throw 'account-changed';
    const room = destination === 'room';
    try {
      await invoke('market_call', { method: 'POST', path: room ? '/room/messages' : '/community/posts',
        body: room ? { body, client_id: clientId } : { body } });
    } catch (e) { throw refusal(e); }
  };
}
