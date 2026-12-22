import type { Profile } from '../../services/community.ts';

/** The Orien wallet a tip to them goes to: the one they chose if they proved it, else the first they proved. */
export function recipientOf(profile: Profile, offline?: boolean): string | undefined {
  const proved = profile.wallets.filter(w => /^[0-9a-f]{64}$/i.test(w.address)).map(w => w.address.toLowerCase());
  return proved.find(a => a === profile.account.wallet?.toLowerCase()) ?? proved[0] ?? (offline ? profile.account.tip_to ?? undefined : undefined);
}
