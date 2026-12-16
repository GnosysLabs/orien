import type { Label } from '../labels.ts';
import { settingsProblem } from './settings.ts';

export interface LinkedWallet {
  address: string;
  name?: string | null;
  solanaAddress?: string | null;
  bitcoin?: string | null;
  evm?: string | null;
  verified: boolean;
}

export interface Links {
  account: number;
  name: string;
  picture?: string | null;
  wallets: LinkedWallet[];
}

export interface ProfileChallenge {
  account: number;
  name: string;
  orn: string;
  nonce: string;
  expires: number;
}

export interface Review {
  challenge: ProfileChallenge;
}

type Change = { address: string } & (
  | { kind: 'icon'; emoji: string }
  | { kind: 'rename'; name: string }
  | { kind: 'forget' }
  | { kind: 'recovery' }
  | { kind: 'unlink'; account: number }
  | { kind: 'confirm'; account: number; challenge: ProfileChallenge }
);

export interface OrnApproval {
  walletConnectSignIn?: boolean | null;
  windows: boolean;
  enabled: boolean;
  temporary: boolean;
}

export type Invitation = { code: string } | { emoji: string };
export type ReceiveWallets = (progress: (step: Invitation) => void, signal: AbortSignal) => Promise<void>;

export interface WalletManager {
  receive?: ReceiveWallets;
  ornApproval?(owner: string): Promise<OrnApproval | null>;
  manageWalletConnectSignIn?(owner: string, enabled: boolean): Promise<void>;
  manageOrnApproval?(owner: string, enabled: boolean): Promise<void>;
  add(name: string, restore: false | { account: number }): Promise<string>;
  list(): Promise<Links>;
  quote(address: string, account: number): Promise<Review>;
  change(request: Change): Promise<void>;
}

export function walletProblem(error: unknown, t: (key: Label) => string): string {
  if (typeof error === 'string') {
    if (/wallet_request|unknown command|orn_approval_status/i.test(error)) return t('Open the latest Wallet 2.0 desktop build to use these settings.');
    if (error === 'refused') return t('Orien Network declined the wallet request. Refresh to check your links.');
    if (error.includes(' ')) return error;
  }
  return t(settingsProblem(error));
}
