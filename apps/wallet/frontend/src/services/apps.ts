export interface MiniApp {
  id: string;
  name: string;
  description: string;
  version: string;
  permissions: string[];
  servers: string[];
  bestWithController?: boolean;
  minWallet?: string;
}

export interface Installed extends MiniApp {
  icon_data: string | null;
  dev: boolean;
}

export interface Listing extends MiniApp {
  icon: string;
  about: string;
  screenshots: string[];
  category: string;
  developer?: { name: string } | null;
  size: number;
}

export type Action = 'open' | 'add' | 'remove';
export interface AppsClient {
  library(): Promise<{ apps: Installed[]; developer: boolean }>;
  discover(): Promise<Listing[]>;
  sync(): Promise<boolean>;
  folder(): Promise<string | null>;
  manage(kind: Action, id: string): Promise<void>;
}

export function asset(path?: string) {
  if (!path?.startsWith('/api/market/apps/')) return;
  const url = new URL(path, 'https://orien.network');
  if (url.pathname.startsWith('/api/market/apps/')) return url.href;
}

export function issue(error: unknown): string {
  const text = String(error);
  if (/apps_request.*not found/i.test(text)) return 'Open the new Wallet 2.0 Live build to use Apps.';
  if (text === 'locked') return '';
  if (/^(https?:|error:|unavailable$)/i.test(text)) return 'Couldn’t connect to Orien Network. Try again.';
  return text;
}
