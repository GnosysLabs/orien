import type { Label } from '../labels.ts';
import { formatAmount } from './amount.ts';

// Shapes mirror apps/wallet/src/staking.rs (what this wallet has staked) and
// crates/market/src/validators.rs (Orien Network's list with health checks).
export interface Raise { percent: string; epoch: number; hours: number }
export interface NetValidator {
  account: string; own: string; delegated: string; backers: number; room: string; full: boolean;
  commission: string; raise: Raise | null; chosen: boolean;
}
export interface Behind { validator: string; amount: string; plain: string; fresh: string | null }
export interface Returning { validator: string; amount: string; hours: number }
export interface Staking {
  open: boolean; opens_at: number | null; epoch: number; agreed: boolean; address: string;
  behind: Behind[]; returning: Returning[]; staked: string; coming: string;
  validators: NetValidator[]; own: NetValidator | null; own_stake: Behind | null; rate_set: boolean | null;
  fee: string; least: string; most_validators: number; wait_hours: number; raise_hours: number;
  weight_cap: number; most_commission: string;
}
export interface Check { id: string; ok: boolean; says: string }
export interface Page { name?: string; bio?: string; website?: string | null; picture?: string | null }
export interface Operator { id?: number; name?: string; picture?: string | null }
export interface Listed {
  served?: number; agreed?: number; node_epoch?: number | null;
  public_access?: { tested: number; answered: number; current: number; oldest: number | null };
  miner_reports?: { against: number; reports: number; shares: number; observed_at: number; out_of_reach: boolean } | null;
  account: string; address: string; own_stake: string; staked_behind: string; backers: number; room: string;
  commission_percent: string; commission_set: boolean | null; raise: { from_epoch: number; percent: string } | null;
  profile: Page | null; own_page: boolean; operator: Operator | null; checks: Check[]; stakeable: boolean;
}
export interface Directory { epoch: number; open: boolean; validators: Listed[] }

/** Keep the owner and existing positions out of the discovery lists. */
export function stakingGroups(now: Pick<Staking, 'address' | 'behind'> | undefined, wallet: string, directory: Listed[]) {
  const held = now?.behind.map(b => b.validator) ?? [];
  const excluded = new Set([wallet, now?.address ?? wallet, ...held]);
  const size = (v: Listed) => BigInt(v.own_stake || '0') + BigInt(v.staked_behind || '0');
  const others = directory.filter(v => !excluded.has(v.account))
    .sort((a, b) => size(b) > size(a) ? 1 : size(b) < size(a) ? -1 : 0);
  return {
    accounts: [...held, ...others.filter(v => v.stakeable).map(v => v.account)],
    unavailable: others.filter(v => !v.stakeable).map(v => v.account),
  };
}

export interface Checked { caution: string | null; fee?: string }
export interface Sent { earlier?: boolean }
export type Order =
  | { action: 'stake' | 'unstake'; validator: string; amount: string }
  | { action: 'commission'; percent: string };

export interface ValidatorPage {
  verified: boolean; page: Page | null;
}
export interface Stakes {
  now(): Promise<Staking>;
  validators(): Promise<Directory>;
  check(order: Order): Promise<Checked>;
  send(order: Order, password: string | null): Promise<Sent>;
  /** Orien Network's own page for this validator, when this wallet is signed in. */
  page?(account: string): Promise<ValidatorPage | null>;
  save?(account: string, page: { name: string; bio: string; website: string }): Promise<ValidatorPage>;
  picture?(account: string, data: string): Promise<ValidatorPage>;
  removePicture?(account: string): Promise<ValidatorPage>;
}

// Amounts are counted in whole units (a billionth of an ORN), never as
// fractions a computer can round.
export function toUnits(text: string): bigint | null {
  const m = /^(\d*)(?:\.(\d{0,9}))?$/.exec(String(text ?? '').replace(/[,\s]/g, ''));
  if (!m || (!m[1] && !m[2])) return null;
  return BigInt(m[1] || '0') * 1_000_000_000n + BigInt((m[2] || '').padEnd(9, '0'));
}
export function plain(units: bigint): string {
  const whole = units / 1_000_000_000n;
  const fraction = String(units % 1_000_000_000n).padStart(9, '0').replace(/0+$/, '');
  return fraction ? whole + '.' + fraction : String(whole);
}
export function grouped(units: bigint): string {
  const [whole = '0', fraction] = plain(units).split('.');
  return whole.replace(/\B(?=(\d{3})+(?!\d))/g, ',') + (fraction ? '.' + fraction : '');
}
/** As Home writes balances: two decimals, or enough to show a small one. */
export const brief = (text: string | null | undefined) => text ? formatAmount(text, false).replace(/\.00$/, '') : '—';

// Each check in the app's own words. The operator also sees what Orien
// Network found, in full.
export const failing: Record<string, Label> = {
  reachable: 'A connection check failed.',
  sync: 'Out of sync.',
  public: 'Public access is limited.',
  suspended: 'Voting power suspended.',
  agreeing: 'It is new, or it has missed recent checkpoints.',
  current: 'It runs an old release.',
  chosen: "It isn't one of this hour's validators, so ORN behind it would earn nothing.",
  room: 'It is full: more ORN behind it would not count or earn.',
  named: 'Nobody has put a name to it.',
  priced: "Its operator hasn't set a commission yet.",
  steady: 'Its commission is about to rise.',
};
export const passing: Record<string, Label> = {
  reachable: 'The directory received a reply.',
  agreeing: 'It keeps up with the checkpoints.',
  current: 'It runs a current release.',
  chosen: "It is one of this hour's validators.",
  room: 'It has room for more ORN.',
  named: 'It has a name.',
  priced: 'Its commission is set.',
  steady: 'No commission raise is on the way.',
};

// Older directories folded a failed read into false. The check detail
// still distinguishes it from a confirmed unset commission.
export function directoryRateSet(listed?: Listed): boolean | null {
  if (listed?.commission_set !== false) return listed?.commission_set ?? null;
  const check = listed.checks?.find(c => c.id === 'priced' && !c.ok);
  return check?.says === 'Whether its operator has set a commission could not be read just now.' ? null : false;
}

export function checkLabel(check: Check, status: boolean | null): Label | undefined {
  if (!check.ok && check.id === 'priced' && status !== false) return 'The commission status is temporarily unavailable.';
  return (check.ok ? passing : failing)[check.id];
}

// Some miners fail to connect now and then wherever they mine from: healthy
// validators sit near 1% of reports. Warn from 1 report in 20, once the
// hour has enough reports to judge, well before the validators count one
// out of reach (more than half; see orien_net::reach).
export const MINERS_WARN_SHARE = 20;
export const MINERS_WARN_LEAST = 100;
export function minersWarn(m?: Listed['miner_reports']): boolean {
  if (!m) return false;
  return m.out_of_reach || (m.reports >= MINERS_WARN_LEAST && m.against * MINERS_WARN_SHARE >= m.reports);
}

// A report represents a share, not a distinct miner or a wallet. Show
// partial failures even when the directory still allows staking.
export function healthRows(v?: Listed, all = false) {
  const rows: { label: Label; count: string; warn: boolean }[] = [];
  function count(label: Label, n: number, total: number, warn: boolean) {
    if (Number.isSafeInteger(n) && Number.isSafeInteger(total) && n >= 0 && n <= total && total > 0)
      rows.push({ label, count: n.toLocaleString() + ' / ' + total.toLocaleString(), warn });
  }
  if (!v) return rows;
  const a = v.public_access, m = v.miner_reports;
  if (a?.tested) {
    if (all || a.answered < a.tested) count('External checks answered', a.answered, a.tested, a.answered < a.tested);
    if (a.current < a.answered) count('Up-to-date replies', a.current, a.answered, true);
  } else if (all) rows.push({ label: 'No recent external checks', count: '', warn: false });
  if (m && (all || minersWarn(m))) count('Miner reports of failed connections', m.against, m.reports, minersWarn(m));
  if (all && v.served && v.agreed != null) count('Checkpoint participation', v.agreed, v.served, false);
  return rows;
}

export function website(listed: Listed | undefined): string | null {
  const url = listed?.own_page ? listed.profile?.website : null;
  return url && /^https:\/\/[^\s"'<>]+$/.test(url) ? url : null;
}
export const site = (url: string) => url.replace(/^https:\/\/(www\.)?/, '').replace(/[/?#].*$/, '');
