import type { CommunityClient, CommunityRequest, Results } from '../services/community.ts';
import type { Invoke } from './crew-client.ts';

// The mobile shell already supplies the signed-in Market session. Never cache
// a private journal or retry a write whose reply may have been lost.
export function passportClient(viewer: number | undefined, invoke: Invoke, current: () => boolean): CommunityClient {
  function guard() {
    if (!current()) throw 'account-changed';
  }
  return {
    async picture(name) {
      guard();
      const picture = await invoke<string>('market_image', { name });
      guard();
      return picture;
    },
    async request<R extends CommunityRequest>(user: number | null, request: R): Promise<Results[R['kind']]> {
      guard();
      if (!viewer || user !== viewer) throw 'account-changed';
      let path: string, body;
      switch (request.kind) {
        case 'passport': path = '/community/passport'; body = request.change; break;
        case 'stamp_inbox': path = '/community/passport/incoming'; break;
        case 'members': path = '/community/members?q=' + encodeURIComponent(request.term); break;
        case 'profile': path = '/users/' + encodeURIComponent(request.name); break;
        default: throw 'unavailable';
      }
      let reply;
      try {
        reply = await invoke<Results[R['kind']]>('market_call', { method: body ? 'POST' : 'GET', path, body: body ?? null });
      } catch (error) {
        guard();
        const reason = String(error).toLowerCase();
        if (/signin:|sign in|signed-out/.test(reason)) throw 'signed-out';
        if (reason.includes('passport stale')) throw 'stamp-stale';
        if (reason.includes('passport pause')) throw 'stamp-pause';
        if (reason.includes('not taking messages')) throw 'declined';
        if (/too many requests|limit|today/.test(reason)) throw 'slow-down';
        if (reason.includes('recovery')) throw 'recovery';
        if (reason.includes('meant to trick an ai')) throw 'ai-trick';
        if (reason.includes('cannot be posted')) throw 'moderated';
        if (/check.*unavailable|can.t be checked/.test(reason)) throw 'checks-down';
        if (reason.includes('not found')) throw 'not-found';
        if (/can.t be reached|couldn.t do that|can.t read/.test(reason)) throw body ? 'unconfirmed' : 'unavailable';
        throw 'refused';
      }
      guard();
      if (request.kind === 'passport' || request.kind === 'stamp_inbox') {
        if ((reply as Results['stamp_inbox'] | Results['passport'])?.viewer !== viewer) throw 'account-changed';
      }
      return reply;
    }
  };
}
