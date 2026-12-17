export const trackers = {
  orn: ['ORN market', 'ORIEN', 'Xendris or ORIEN Exchange', 'Latest trade, bid, ask and 24h volume'],
  watch: ['Watchlist', 'Markets', 'CoinLore', 'Prices and seven-day trends for your stars'],
  top: ['Top coins', 'Markets', 'CoinLore', 'Top 100 by market cap'],
  alerts: ['Price alerts', 'Markets', 'CoinLore', 'Up to three desktop price alerts'],
  network: ['Network', 'ORIEN', 'Explorer', 'Hashrate, miners, validators and epoch'],
  mining: ['My mining', 'ORIEN', 'Wallet miner', 'Rigs, hashrate and mining rewards'],
  staking: ['Staking', 'ORIEN', 'Explorer', 'Your stake and the next epoch'],
  rays: ['Rays', 'ORIEN', 'Community', 'Balance, streak and pending Rays'],
  weather: ['Weather', 'Weather', 'MET Norway', 'Hourly and seven-day forecasts for two cities'],
  crypto: ['Crypto headlines', 'News', 'Bitcoin Optech & Ethereum Foundation', 'Updates from Bitcoin and Ethereum'],
  news: ['ORIEN news', 'News', 'ORIEN Network', 'Articles and release notes'],
  youtube: ['YouTube', 'Social', 'YouTube', 'Follow channels and watch their latest uploads'],
  clocks: ['World clocks', 'Time', 'Device clock', 'Local time in up to eight cities'],
} as const;
export type Tile = keyof typeof trackers;
export const tiles = Object.keys(trackers) as Tile[];
export type Alert = { coin: number; above: boolean; usd: number; fired: boolean };
export type OrnSource = 'xendris' | 'orien';
export type NexusBoard = {
  orn_source?: OrnSource;
  youtube?: string[];
  tiles: Tile[]; stars: number[]; alerts: Alert[]; cities: string[]; clocks: string[]; fahrenheit: boolean;
};
export function defaults(): NexusBoard {
  return { tiles: ['orn', 'watch', 'network', 'mining', 'weather', 'crypto'],
    stars: [90, 80, 48543, 58, 2], alerts: [], cities: ['London'],
    clocks: ['Los Angeles', 'New York', 'London', 'Tokyo'], fahrenheit: false };
}
export function move(list: Tile[], from: number, to: number) {
  const next = list.slice();
  if (from > 0 && to > 0 && from < list.length && to < list.length)
    next.splice(to, 0, next.splice(from, 1)[0]!);
  return next;
}
export type Coin = {
  id: number; symbol: string; name: string; rank: number; price: number;
  hour: number | null; day: number | null; week: number | null;
  cap: number | null; volume: number | null; line?: number[];
};
export type Story = { title: string; date: string; url: string };
export type Forecast = [string, number, string][];
export type Feed<T> = { data: T | null; at: number; loading: boolean; stale: boolean };
export type Feeds = {
  xendris?: Feed<{ last: number; bid: number | null; ask: number | null; volume: number | null; change: number | null }>;
  xendris_trades?: Feed<{ time: number; price: number; orn: number }[]>;
  markets?: Feed<{ coins: Coin[]; synced: string }>;
  cities?: [string, string][];
  weather?: Record<string, Feed<Forecast>>;
  bitcoin?: Feed<Story[]>; ethereum?: Feed<Story[]>;
};

export function fresh(market: Feeds['markets'], time: number) {
  if (!market?.data || market.stale) return false;
  const age = time - Date.parse(market.data.synced);
  return age >= -120000 && age < 300000 && time - market.at * 1000 < 180000;
}
export function reached(alert: Alert, coin: Coin) {
  return !alert.fired && alert.coin === coin.id && (alert.above ? coin.price > alert.usd : coin.price < alert.usd);
}
export function forecast(points: Forecast, zone: string, now: number) {
  const fmt = new Intl.DateTimeFormat('en-CA', { timeZone: zone, dateStyle: 'short' });
  const days = new Map<string, { time: number; min: number; max: number }>();
  const hours = [];
  for (const [date, temp, symbol] of points) {
    const time = Date.parse(date);
    if (time < now - 3600000 || !Number.isFinite(time)) continue;
    if (time < now + 12 * 3600000) hours.push({ time, temp, symbol });
    const key = fmt.format(time);
    const day = days.get(key) ?? { time, min: temp, max: temp };
    day.min = Math.min(day.min, temp);
    day.max = Math.max(day.max, temp);
    days.set(key, day);
  }
  return { hours: hours.slice(0, 12), days: [...days.values()].slice(0, 7) };
}
