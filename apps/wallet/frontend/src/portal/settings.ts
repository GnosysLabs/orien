import type { Device, Me, SettingsRequest, SettingsService } from '../services/settings.ts';
import { ask, forget, get, picture, post, put, remove, same } from './network.ts';
import pkg from '../../package.json' with { type: 'json' };

// The parts of the app's Settings that are about the account (src-tauri/src/settings.rs).

const device = { version: pkg.version, live: false, lockAvailable: false, systemAlerts: false, login: null, update: null,
  lock: false, sync: false, background: false, awake: false, updates: false, received: false, mining: false, staking: false,
  messages: false, community: false, developer: false } satisfies Device;

function account({ account: a }: { account?: Me | null }): Me {
  if (!a?.id || !a.name) throw 'unavailable';
  const { id, name, bio, contact, messages_from, picture, banner } = a;
  return { id, name, bio, contact, messages_from, picture, banner };
}

/** The computer's own name for itself, short: what a problem report says the app runs on. */
const system = () => ('Browser · ' + navigator.userAgent.replace(/^Mozilla\/5\.0 /, '')).slice(0, 80);

async function request(r: SettingsRequest): Promise<any> {
  switch (r.kind) {
    case 'device': return device;
    case 'email': return post('email/start', { email: r.email.trim() });
    case 'sign_in': {
      forget();
      const answer = await post('email/finish', { email: r.email.trim(), code: r.code, name: r.name.trim() });
      if (answer.needs_name === true) return { needsName: true };
      account(answer);
      return { needsName: false };
    }
    case 'me': return account(await get('me'));
    case 'save_profile': {
      const { name, bio, telegram, x, discord, messages_from } = r.profile;
      await same(r.viewer);
      return account(await put('me', { name: name.trim(), bio: bio.trim(), messages_from,
        contact: { telegram: telegram.trim(), x: x.trim(), discord: discord.trim() } }));
    }
    case 'picture': {
      const bytes = picture(r.data);
      await same(r.viewer);
      return account(await ask(r.banner ? 'me/banner' : 'me/picture', { method: 'POST', bytes, write: true }));
    }
    case 'remove_banner': await same(r.viewer); return account(await remove('me/banner'));
    case 'referrals': {
      const viewer = (await get('me')).account?.id;
      const data = await get('me/referrals').catch(error => {
        if (error === 'not-found') return { active: false, open: false };
        throw error;
      });
      return { ...data, viewer };
    }
    case 'apply_referral': {
      if (!/^[0-9a-f]{12}$/i.test(r.code)) throw 'invalid';
      await same(r.viewer);
      return { ...await post('me/referrals', { code: r.code }), viewer: r.viewer };
    }
    case 'report': {
      const { where, what, place, email, app } = r.report;
      return post('app-reports', { where, what: what.trim(), trail: [], errors: [],
        app: { version: 'Portal ' + pkg.version, system: system(), window: app.window },
        ...(place?.trim() ? { place: place.trim() } : {}), ...(email?.trim() ? { email: email.trim() } : {}) });
    }
    default: throw 'unavailable';
  }
}
export const settings: SettingsService = { request };
