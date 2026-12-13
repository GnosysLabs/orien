import type { Unit } from '../../services/wallet.ts';

export type Panel = 'Payment details' | 'Settings' | 'Contacts' | 'Explorer' | 'Staking' |
  'Mining' | 'Your wallet' | 'Notifications';

export const assets: Record<Unit, string> = { ORN: 'Orien', SOL: 'Solana', USDC: 'USD Coin' };
