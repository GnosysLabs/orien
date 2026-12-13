import type { Unit } from '../../services/wallet.ts';

export type Panel = 'Payment details' | 'Receive' | 'Settings' | 'Contacts' | 'Staking' |
  'Mining' | 'Your wallet' | 'Notifications';

export type Destination = Panel | 'Explorer' | 'Messages';

export const assets: Record<Unit, string> = { ORN: 'Orien', SOL: 'Solana', USDC: 'USD Coin' };
