import type { Unit } from '../../services/wallet.ts';

export type Panel = 'Payment details' | 'Receive' | 'Send' | 'Settings' | 'Contacts' | 'Staking' |
  'Your wallet' | 'Notifications';

export type Destination = Panel | 'Apps' | 'Explorer' | 'Messages' | 'Mining' | 'Community' | 'Exchanges';

export const assets: Record<Unit, string> = { ORN: 'Orien', SOL: 'Solana', USDC: 'USD Coin' };
