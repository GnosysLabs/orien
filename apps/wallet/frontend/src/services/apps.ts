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
  developer?: { name: string; picture?: string | null } | null;
  size: number;
}

export type Said = Record<string, string | null>;
export type Action = 'open' | 'add' | 'remove';
export interface AppsClient {
  library(): Promise<{ apps: Installed[]; developer: boolean }>;
  discover(): Promise<Listing[]>;
  artwork(path: string): Promise<string>;
  /** The makers' own words in `lang`: the descriptions of `ids`, the longer text of `about`.
   *  Null: already in that language. Left out: not translated just now. */
  words(lang: string, ids: string[], about?: string): Promise<{ descriptions: Said; about: Said }>;
  sync(): Promise<boolean>;
  reorder(ids: string[]): Promise<void>;
  folder(): Promise<string | null>;
  manage(kind: Action, id: string): Promise<void>;
}

export function asset(path?: string) {
  const origin = 'https://orien.network';
  if (path?.startsWith(origin + '/')) path = path.slice(origin.length);
  if (!path?.startsWith('/api/market/apps/')) return;
  const url = new URL(path, origin);
  if (url.pathname.startsWith('/api/market/apps/')) return { path, url: url.href };
}

export function issue(error: unknown): string {
  const text = String(error);
  if (/apps_request.*not found/i.test(text)) return 'Open the new Wallet 2.0 Live build to use Apps.';
  if (text === 'locked') return '';
  if (/^(https?:|error:|unavailable$)/i.test(text)) return 'Couldn’t connect to Orien Network. Try again.';
  return text;
}
