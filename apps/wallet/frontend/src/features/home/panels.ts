import type { Unit } from '../../services/wallet.ts';

export type Panel = 'Payment details' | 'Receive' | 'Send' | 'Settings' | 'Contacts' | 'Staking' |
  'Your wallet';

export type Destination = Panel | 'Nexus' | 'WalletConnect' | 'Apps' | 'Explorer' | 'Messages' | 'Mining' | 'Community' | 'Crew' | 'Orienverse' | 'OrienTube' | 'Collectables' | 'Exchange' | 'More';

// Home tabs represent networks. Token selection stays inside the network.
export const networkOf = (unit: Unit) => unit === 'USDC' ? 'SOL' : unit;
export const assets: Record<Unit, string> = { ORN: 'Orien', SOL: 'Solana', USDC: 'USD Coin' };
