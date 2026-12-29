// Commands deliberately use the active desktop session and selected wallet.
// The webview never supplies a wallet path, a mining endpoint or a rig report.
export type MinerAction =
  | { kind: 'status' | 'stop' | 'cancel' | 'pages' | 'restart' }
  | { kind: 'start' | 'set'; threads: number }
  | { kind: 'benchmark'; threads: number; start: boolean }
  | { kind: 'battery'; on: boolean };

export interface Status {
  running: boolean;
  address: string | null;
  threads: number;
  cores: number;
  epoch: number | null;
  one_in: number | null;
  tries_per_second: number;
  found: number;
  taken: number;
  preparing: boolean;
  light: boolean;
  large_pages: boolean;
  problem: string | null;
  bench: { step: number; steps: number; threads: number } | null;
}

export interface MinerView {
  status: Status;
  seconds: number;
  threads: number;
  configured: boolean;
  last_reward?: { amount: string; time: number } | null;
  sweet: { threads: number; cores: number; tries_per_second: number } | null;
  settings_error?: boolean;
  report_error?: boolean;
  power_warning?: string | null;
  pages?: { supported: boolean; ready: boolean; sign_out: boolean; windows: boolean };
  // Only a host with an Android charge guard supplies these.
  on_battery?: boolean;
  paused?: string | null;
}

export interface Rig {
  id: string;
  name: string;
  kind: 'rig' | 'app';
  system?: string | null;
  version?: string | null;
  machine?: string | null;
  online: boolean;
  mining: boolean;
  tries_per_second: number;
  threads: number;
  last_seen: number;
}

export interface Fleet {
  viewer: number;
  rigs: Rig[];
  this: string | null;
  code?: string;
  wanted: number;
  online_for: number;
}

export type RigEdit = { kind: 'rename'; id: string; name: string } | { kind: 'remove'; id: string } | { kind: 'rotate' };
export type Point = { time: number; speed: number };

export interface Miner {
  command(action: MinerAction): Promise<MinerView>;
  list?(pairing: boolean): Promise<Fleet>;
  edit?(viewer: number, change: RigEdit): Promise<void>;
  /** Removes those of `ids` that are offline paired rigs. `more` asks for another round with the rest. */
  clear?(viewer: number, ids: string[]): Promise<{ removed: string[]; more: boolean }>;
  history?: Point[];
}

export function validThreads(threads: number, cores: number) {
  return Number.isSafeInteger(cores) && Number.isSafeInteger(threads) && threads >= 1 && threads <= cores;
}

export function checkView(view: MinerView) {
  const s = view?.status;
  if (!s || typeof s.running !== 'boolean' || !validThreads(view.threads, s.cores)
    || (s.running && (typeof s.address !== 'string' || !s.address || !validThreads(s.threads, s.cores)))
    || ![s.tries_per_second, s.found, s.taken, view.seconds].every(n => Number.isFinite(n) && n >= 0)
    || (view.sweet && (view.sweet.cores !== s.cores || !validThreads(view.sweet.threads, s.cores)
      || !Number.isFinite(view.sweet.tries_per_second) || view.sweet.tries_per_second <= 0))
    || (s.bench && (!Number.isSafeInteger(s.bench.steps) || !Number.isSafeInteger(s.bench.step)
      || s.bench.steps < 1 || s.bench.step < 0 || s.bench.step > s.bench.steps
      || (s.bench.step && !validThreads(s.bench.threads, s.cores))))) throw 'unavailable';
  return view;
}

export function speed(status?: Status) {
  return status?.running && !status.preparing ? status.tries_per_second : 0;
}

export function record(points: Point[], status: Status, now: number) {
  const last = points[points.length - 1];
  const keep = points.filter(p => p.time >= now - 1_800_000 && p.time <= now);
  if (last && last.time <= now && now - last.time < 4000) return keep;
  return [...keep, { time: now, speed: speed(status) }];
}

export function estimate(perHour: number) {
  if (!Number.isFinite(perHour) || perHour <= 0) return;
  if (perHour >= 0.75) return { value: Math.round(perHour), unit: 'shares' as const };
  const hours = 1 / perHour;
  return hours < 36 ? { value: Math.round(hours), unit: 'h' as const }
    : { value: Math.round(hours / 24), unit: 'd' as const };
}

export function validCode(code?: string) {
  return !!code && /^[A-HJKMNP-Z2-9]{4}-[A-HJKMNP-Z2-9]{4}$/.test(code);
}

export function checkFleet(fleet: Fleet) {
  if (!fleet || !Number.isSafeInteger(fleet.viewer) || !Array.isArray(fleet.rigs)
    || !(fleet.wanted > 0) || !Number.isFinite(fleet.wanted)
    || new Set(fleet.rigs.map(r => r.id)).size !== fleet.rigs.length
    || fleet.rigs.some(r => typeof r.id !== 'string' || !r.id || typeof r.name !== 'string'
      || (r.kind !== 'app' && r.kind !== 'rig') || (r.system != null && typeof r.system !== 'string')
      || typeof r.online !== 'boolean' || typeof r.mining !== 'boolean' || !Number.isFinite(r.tries_per_second)
      || r.tries_per_second < 0 || !Number.isFinite(r.last_seen))) throw 'unavailable';
  return fleet;
}

/** Whether reads of the rigs have failed for long enough, since `failing`, that the last answer no longer counts. */
export function lostRigs(failing: number | undefined, now: number) {
  return failing !== undefined && now - failing > 25_000;
}

const named = (r: Rig) => 'name:' + r.name.toLowerCase() + '|' + (r.system ?? '');

export const systems: Record<string, string> = { macos: 'Mac', windows: 'Windows', linux: 'Linux', android: 'Android', ios: 'iPhone' };

/** Whether every word of the search is in the rig's name, state or system. Not its
 *  version: a number is looked for in the names. */
export function matchesRig(rig: Rig, query: string, state = '') {
  const os = rig.system?.split('-')[0] ?? '';
  const text = [rig.name, state, systems[os] ?? os, rig.kind === 'app' ? 'Orien Wallet' : ''].join('\n').toLowerCase();
  return query.toLowerCase().split(/\s+/).every(word => text.includes(word));
}

/** Use the same offline status as the list. Exclude rigs waiting for their
 *  first report, this device and any machine also running Orien Wallet. */
export function unusedRigs(fleet: Fleet) {
  const apps = fleet.rigs.filter(r => r.kind === 'app');
  return fleet.rigs.filter(r => r.kind === 'rig' && r.id !== fleet.this && !r.online && r.last_seen > 0
    && !apps.some(a => (!!r.machine && a.machine === r.machine) || named(a) === named(r)))
    .sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true }));
}

// Wallet and CLI can report the same machine. Prefer the mining, online,
// then most recent entry. Two untagged rigs with identical names can be distinct.
// The Market says which rigs are online, by its own clock. That stands until its
// next answer: a reading is not aged here, or rigs would drop out of the total
// while the window is in the background and climb back in afterwards. `lost` is
// for when the Market has not answered for a while.
export function machines(fleet: Fleet, local: Status | undefined, now: number, lost = false) {
  const score = (r: Rig) => (r.mining ? 2 : 0) + Number(r.online);
  const tags = new Map(fleet.rigs.filter(r => r.machine).map(r => [named(r), r.machine]));
  // Cloned Linux images can give independently paired CLI rigs the same
  // machine ID. Only trust a tag on its own when it identifies at most one rig.
  const seen = new Set<string>();
  const shared = new Set<string>();
  for (const r of fleet.rigs) {
    if (r.kind !== 'rig' || !r.machine) continue;
    if (seen.has(r.machine)) shared.add(r.machine);
    seen.add(r.machine);
  }
  const groups = new Map<string, Rig[]>();
  for (let rig of fleet.rigs) {
    if (rig.id === fleet.this && local) {
      rig = { ...rig, online: true, mining: speed(local) > 0, threads: local.threads,
        tries_per_second: speed(local), last_seen: Math.floor(now / 1000) };
    } else if (lost || !rig.online) {
      rig = { ...rig, online: false, mining: false, tries_per_second: 0 };
    }
    const tag = rig.machine || tags.get(named(rig));
    const key = !tag ? named(rig) : shared.has(tag) ? named(rig) + '|' + tag : tag;
    const group = groups.get(key) ?? [];
    group.push(rig);
    groups.set(key, group);
  }
  const rows: Rig[] = [];
  for (const [key, group] of groups) {
    if (key.startsWith('name:') && new Set(group.map(r => r.kind)).size < group.length) rows.push(...group);
    else rows.push(group.reduce((a, b) => score(b) > score(a) ||
      (score(b) === score(a) && b.last_seen > a.last_seen) ? b : a));
  }
  return rows.sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true })
    || a.id.localeCompare(b.id));
}
