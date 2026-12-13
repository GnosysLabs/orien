import { settingsProblem } from './settings.ts';

export interface LinkedWallet {
  address: string;
  name?: string | null;
  solanaAddress?: string | null;
  verified: boolean;
  submitted: boolean;
}

export interface Links {
  account: number;
  name: string;
  wallets: LinkedWallet[];
}

export interface Review {
  to: string;
  payment: string | null;
  fee: string | null;
  total: string | null;
  waiting: boolean;
}

type Change = { address: string } & (
  | { kind: 'icon'; emoji: string }
  | { kind: 'rename'; name: string }
  | { kind: 'forget' }
  | { kind: 'unlink'; account: number }
  | { kind: 'confirm'; account: number; to: string; payment: string | null }
);

export interface WalletManager {
  add(name: string, restore: boolean): Promise<string>;
  list(): Promise<Links>;
  quote(address: string, account: number): Promise<Review>;
  change(request: Change): Promise<void>;
}

export function walletProblem(error: unknown): string {
  if (typeof error === 'string') {
    if (/wallet_request|unknown command/i.test(error)) return 'Reopen the latest Wallet 2.0 build to manage wallets.';
    if (error === 'refused') return 'Orien Network declined the wallet request. Refresh to check your links.';
    if (error.includes(' ')) return error;
  }
  return settingsProblem(error);
}
