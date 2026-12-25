import type { Device, Me, SettingsRequest, SettingsService } from '../services/settings.ts';
import type { Links, WalletManager } from '../services/management.ts';

// Sample Settings data, so the preview shows every Settings page the way the
// app does. Nothing here reaches a network, a keychain or a file.
export function sampleSettings(): SettingsService {
  let device: Device = {
    lock: true, sync: true, login: true, background: true, awake: false, updates: true,
    received: true, mining: true, staking: true, messages: true, community: false, developer: false,
    systemAlerts: true, lockAvailable: true, version: '2.0.3', live: true, update: { current: true },
  };
  let me: Me = {
    id: 7, name: 'alex_m', bio: 'Mining since the first week. Ask me about rigs.', picture: null, banner: null,
    contact: { telegram: 'alex_m', x: '', discord: 'alex_m' }, messages_from: 'everyone',
  };
  const answers = {
    device: () => device,
    set: (r: Extract<SettingsRequest, { kind: 'set' }>) => (device = { ...device, [r.key]: r.on }),
    me: () => me,
    save_profile: (r: Extract<SettingsRequest, { kind: 'save_profile' }>) => (me = { ...me, ...r.profile, contact: {
      telegram: r.profile.telegram, x: r.profile.x, discord: r.profile.discord } }),
    referrals: () => ({
      viewer: 7, reward: 7, active: true, open: true, code: 'A1B2C3D4E5F6', link: 'https://orien.network/r/sample',
      can_invite: true, can_claim: false, invited: 4, completed: 2, invite_limit: 20, paid: 14, hours_required: 10, claim: null,
    }),
    pair: () => ({ token: 'sample', emoji: '🌙 🚀 🪐', wallets: [{ name: 'Main wallet', address: 'sample-main-only' }] }),
    pair_send: () => ({ count: 1 }),
    pair_cancel: () => null,
    report: () => null,
  } as Record<string, (request: never) => unknown>;
  return {
    async request(request) {
      const answer = answers[request.kind];
      if (!answer) throw 'refused';
      return answer(request as never) as never;
    },
  };
}

export function sampleManager(): WalletManager {
  const links: Links = {
    account: 7, name: 'alex_m', picture: null,
    wallets: [
      { address: 'sample-main-only', name: 'Main wallet', solanaAddress: 'sample-sol-main', bitcoin: 'sample-btc-main', evm: 'sample-evm-main', verified: true },
      { address: 'sample-savings-only', name: 'Savings', verified: false },
      { address: 'sample-laptop-only', name: 'Laptop', verified: true },
    ],
  };
  return {
    async ornApproval() { return { windows: false, enabled: true, temporary: false }; },
    async manageOrnApproval() {},
    async add() { return 'sample-new-only'; },
    async list() { return links; },
    async quote(address) { return { challenge: { account: links.account, name: links.name, orn: address, nonce: "preview", expires: 0 } }; },
    async change() {},
  };
}
