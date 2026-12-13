import type { Unit } from '../../services/wallet.ts';

export type Panel = 'Payment details' | 'Receive' | 'Settings' | 'Contacts' | 'Staking' |
  'Your wallet' | 'Notifications';

export type Destination = Panel | 'Explorer' | 'Messages' | 'Mining';

export const assets: Record<Unit, string> = { ORN: 'Orien', SOL: 'Solana', USDC: 'USD Coin' };
