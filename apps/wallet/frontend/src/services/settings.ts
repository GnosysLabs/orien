import type { Label } from '../labels.ts';
import { aiTrick } from './posting.ts';

// The desktop exposes only these operations to an unlocked Settings view.
export type DeviceKey = 'lock' | 'sync' | 'login' | 'background' | 'awake' | 'updates'
  | 'received' | 'mining' | 'staking' | 'messages' | 'community' | 'developer';
export type Update = { current?: boolean; failed?: boolean; version?: string; installed?: boolean };
export type Device = Record<Exclude<DeviceKey, 'login'>, boolean> & {
  systemAlerts?: boolean; lockAvailable?: boolean; login: boolean | null; version: string; live: boolean; update?: Update | null;
};
export type Pairing = { token: string; emoji: string; wallets: { name: string; address: string }[] };
export type Sent = { count: number };
export type ReferralClaim = {
  status: 'pending' | 'qualified' | 'paid' | 'closed'; hours: number; verified: boolean; mining_wallet?: string | null;
};
export type Referrals = {
  viewer: number; reward?: number; active: boolean; open: boolean; code?: string | null; link?: string | null; can_invite?: boolean; can_claim?: boolean;
  invited?: number; completed?: number; invite_limit?: number; paid?: number | string; hours_required?: number;
  claim?: ReferralClaim | null;
};
export type ReportBody = {
  where: string; what: string; place?: string; email?: string;
  app: { version: string; system: string; window: string };
};
export type SettingsRequest =
  | { kind: 'device' }
  | { kind: 'extension'; browser: string }
  | { kind: 'set'; key: DeviceKey; on: boolean }
  | { kind: 'update'; install: boolean }
  | { kind: 'email'; email: string }
  | { kind: 'sign_in'; email: string; code: string; name: string }
  | { kind: 'pair'; code: string }
  | { kind: 'pair_send'; token: string }
  | { kind: 'pair_cancel' }
  | { kind: 'referrals' }
  | { kind: 'apply_referral'; viewer: number; code: string }
  | { kind: 'report'; report: ReportBody }
  | { kind: 'me' }
  | { kind: 'save_profile'; viewer: number; profile: ProfileFields }
  | { kind: 'picture'; viewer: number; data: string; banner: boolean }
  | { kind: 'remove_banner'; viewer: number };
export type ProfileFields = {
  name: string; bio: string; telegram: string; x: string; discord: string;
  messages_from: 'everyone' | 'talked' | 'nobody';
};
export type Me = {
  id: number; name: string; bio?: string; picture?: string | null; banner?: string | null;
  contact?: { telegram?: string; x?: string; discord?: string }; messages_from?: ProfileFields['messages_from'];
};

type Results = {
  device: Device; extension: null; set: Device; update: Update; pair: Pairing; pair_send: Sent; pair_cancel: null;
  email: unknown; sign_in: { needsName: boolean }; referrals: Referrals; apply_referral: Referrals;
  me: Me; save_profile: Me; picture: Me; remove_banner: Me; report: unknown;
};
export interface SettingsService {
  request<R extends SettingsRequest>(request: R): Promise<Results[R['kind']]>;
}

export function settingsProblem(e: unknown): Label {
  switch (e) {
    case 'signed-out': return 'Sign in to Orien Network first.';
    case 'storage': return 'Couldn’t access settings. Check disk space and file permissions.';
    case 'account-changed': case 'changed': return 'The account or wallet changed. Reopen this page and try again.';
    case 'profile': return 'Couldn’t read the wallet profile on this computer.';
    case 'permission': return 'Allow notifications for Orien Wallet in your system settings, then try again.';
    case 'login': return 'Check your computer’s startup app settings, then try again.';
    case 'tray': return 'Couldn’t create the tray icon. Try reopening the app.';
    case 'awake': return 'Couldn’t prevent idle sleep on this computer.';
    case 'cancelled': return 'Authentication cancelled. Nothing changed.';
    case 'checking': return 'Checking for updates';
    case 'update': return 'Update failed, try again';
    case 'wrong-password': return "That is not this wallet's password.";
    case 'busy': return 'The previous pairing is still closing. Try again in a moment.';
    case 'pairing': return 'Couldn’t connect. Check the code and make sure the other device is still showing it.';
    case 'expired': return 'Pairing expired. Start again with a new code.';
    case 'no-phrase': return 'None of these wallets has a recovery phrase to transfer.';
    case 'locked': return 'Unlock your wallet to continue.';
    case 'invalid': case 'refused': return 'Check your entry and try again.';
    case 'ai-trick': return aiTrick;
    case 'slow-down': return 'Too many tries. Wait a moment and try again.';
    case 'unconfirmed': return 'The result is uncertain. Refresh before trying again.';
    default: return typeof e === 'string' && /settings_request|unknown command/i.test(e)
      ? 'Open the latest Wallet 2.0 desktop build to use these settings.'
      : "Orien Network couldn't do that just now. Try again in a moment.";
  }
}
