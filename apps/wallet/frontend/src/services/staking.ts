import type { Label, Template } from '../labels.ts';
import type { Positions } from './earnings.ts';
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
// What miners say, in this hour's shares, about reaching one validator
// (MinersSay in crates/market/src/wallets.rs). `miners` and
// `miners_against` come from Market releases that count miners; older
// ones send only the reports.
export interface MinerReports {
  against: number; reports: number; shares: number; observed_at: number; out_of_reach: boolean;
  miners?: number; miners_against?: number;
}
export interface Listed {
  served?: number; agreed?: number; node_epoch?: number | null;
  public_access?: { tested: number; answered: number; current: number; oldest: number | null };
  operator_reports?: MinerReports | null;
  account: string; address: string; own_stake: string; staked_behind: string; backers: number; room: string;
  commission_percent: string; commission_set: boolean | null; raise: { from_epoch: number; percent: string } | null;
  profile: Page | null; own_page: boolean; operator: Operator | null; checks: Check[]; stakeable: boolean;
  /** The release it runs, if it says. */
  release?: string | null;
}
export interface Directory { epoch: number; open: boolean; min_stake?: string; validators: Listed[]; /** The newest release any listed validator runs. */ newest_release?: string | null }

/** Closed to new stakes for now, with nothing wrong: it is full, or its commission is about to rise. */
const pausing = new Set(['room', 'steady']);
const onlyPaused = (v: Listed) => v.checks.some(c => !c.ok) && v.checks.every(c => c.ok || pausing.has(c.id));

/**
 * A commission raise on its way. The network's own list is of the last
 * checkpoint, so one set since then comes from Orien Network's. An epoch is an hour.
 */
export function raiseOf(net?: NetValidator | null, listed?: Listed, directory?: Directory): Raise | null {
  if (net?.raise) return net.raise;
  if (!listed?.raise || !directory) return null;
  const { from_epoch: epoch, percent } = listed.raise;
  return { percent, epoch, hours: Math.max(1, epoch - directory.epoch) };
}

/**
 * Keep the owner and existing positions out of the discovery lists. Full
 * validators and ones whose commission is about to rise stay in the main
 * list, after the ones open to stakes; only those that fail another check
 * are unavailable.
 */
export function stakingGroups(now: Pick<Staking, 'address' | 'behind'> | undefined, wallet: string, directory: Listed[],
  room: (account: string) => bigint | undefined = () => undefined) {
  const held = now?.behind.map(b => b.validator) ?? [];
  const excluded = new Set([wallet, now?.address ?? wallet, ...held]);
  const size = (v: Listed) => BigInt(v.own_stake || '0') + BigInt(v.staked_behind || '0');
  const others = directory.filter(v => !excluded.has(v.account))
    .sort((a, b) => size(b) > size(a) ? 1 : size(b) < size(a) ? -1 : 0);
  const shown = others.filter(v => v.stakeable || onlyPaused(v));
  const open = shown.filter(v => v.stakeable && room(v.account) !== 0n);
  return {
    accounts: [...held, ...[...open, ...shown.filter(v => !open.includes(v))].map(v => v.account)],
    unavailable: others.filter(v => !shown.includes(v)).map(v => v.account),
  };
}

export interface Checked {
  caution: string | null; fee?: string;
  /** For 'add': the room behind the wallet's own validator, now and with the amount added. */
  room?: { before: string; after: string } | null;
  /** For 'add', in whole ORN: how much more still adds room, and how much more still earns. */
  helps?: string; fits?: string;
  own?: OwnNode | null;
}
/** What this wallet's own validator says about itself. */
export interface OwnNode {
  release: string | null;
  /** Null from a release that can't say. */
  updates_itself: boolean | null;
  /** Why nothing can be added to its stake right now. */
  issue: string | null;
}
export interface Sent { earlier?: boolean }
export type Order =
  | { action: 'stake' | 'unstake'; validator: string; amount: string }
  /** More of the wallet's own stake, on the validator it runs. Without an amount, only asks whether and how much. */
  | { action: 'add'; amount?: string }
  | { action: 'commission'; percent: string };

export interface ValidatorPage {
  verified: boolean; page: Page | null;
}
export interface Stakes {
  now(): Promise<Staking>;
  validators(): Promise<Directory>;
  /** What each of these wallets has behind validators. */
  positions?(addresses: string[]): Promise<Positions>;
  check(order: Order): Promise<Checked>;
  send(order: Order, password: string | null): Promise<Sent>;
  /** Orien Network's own page for this validator, when this wallet is signed in. */
  page?(account: string): Promise<ValidatorPage | null>;
  save?(account: string, page: { name: string; bio: string; website: string }): Promise<ValidatorPage>;
  picture?(account: string, data: string): Promise<ValidatorPage>;
  removePicture?(account: string): Promise<ValidatorPage>;
}

/**
 * Asks for the outcome of an order while its amount is being typed: once the
 * typing pauses, and only the latest answer counts.
 */
export function previewer(check: (order: Order) => Promise<Checked>, shown: (result: Checked) => void, failed: (reason: unknown) => void, pause = 400) {
  let turn = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const cancel = () => { turn++; clearTimeout(timer); };
  return {
    cancel,
    ask(order: Order) {
      cancel();
      const mine = turn;
      timer = setTimeout(() => check(order).then(
        result => { if (mine === turn) shown(result); },
        reason => { if (mine === turn) failed(reason); }), pause);
    },
  };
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
  current: 'It runs an old release.',
  chosen: "It isn't one of this hour's validators, so ORN behind it would earn nothing.",
  room: 'This validator is full.',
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

export interface CheckLine { label: Label; values?: string[]; waiting?: boolean }

/**
 * A check in the app's own words, with its numbers. A new validator has to be
 * part of a few checkpoints before it is offered: that is a wait (`waiting`),
 * not a fault, so it reads differently from one that missed checkpoints.
 */
export function checkLine(check: Check, listed: Listed | undefined, status: boolean | null): CheckLine | undefined {
  if (check.id === 'agreeing' && !check.ok) {
    const { served = 0, agreed = served } = listed ?? {};
    if (agreed < served) return { label: 'Missed {0} of its last {1} checkpoints.', values: [String(served - agreed), String(served)] };
    // How many it needs is the Market's to say (SERVED_ENOUGH in crates/market/src/validators.rs).
    const fresh = /^New: it has been a validator for (\d+) checkpoint\(s\)\. It needs (\d+) /.exec(check.says);
    return fresh ? { label: 'New validator: {0} of {1} hourly checkpoints done.', values: fresh.slice(1), waiting: true }
      : { label: 'It has not been one of the validators in the last day.' };
  }
  const label = checkLabel(check, status);
  return label && { label };
}

/**
 * Whether this wallet's validator was staked this hour and joins at the next
 * checkpoint. Until then the network doesn't list it, so it can't be managed.
 */
export function joining(now: Staking | undefined, directory?: Directory): boolean {
  if (!now?.agreed || now.own || !now.own_stake?.fresh) return false;
  return (toUnits(now.own_stake.amount) ?? 0n) >= BigInt(directory?.min_stake || '0');
}

// Some miners fail to connect now and then wherever they mine from, so the
// wallet counts miners, as the validators do: an account with at least 10
// reports this hour, that can't reach a validator when most of its own
// reports say so (orien_net::reach::Tally::miners). Healthy validators sit
// at 0 or 1 of them. Warn from 1 miner in 20, and at least 2, since one
// miner's bad line is not the validator's fault, and always once it is
// reported out of reach. Only the validator's operator is told.
export const MINERS_WARN_SHARE = 20;
export const MINERS_WARN_LEAST = 2;
// Markets that send only reports: from 1 report in 20, of at least 100.
export const REPORTS_WARN_LEAST = 100;

const counted = (n: unknown, total: unknown): n is number =>
  Number.isSafeInteger(n) && Number.isSafeInteger(total) && (n as number) >= 0 && (n as number) <= (total as number) && (total as number) > 0;
/** Whether miners were counted one by one, and there were some. */
const byMiner = (m: MinerReports) => counted(m.miners_against, m.miners);

export function minersWarn(m?: MinerReports | null): boolean {
  if (!m) return false;
  if (m.out_of_reach) return true;
  if (byMiner(m)) return m.miners_against! >= MINERS_WARN_LEAST && m.miners_against! * MINERS_WARN_SHARE >= m.miners!;
  return m.reports >= REPORTS_WARN_LEAST && m.against * MINERS_WARN_SHARE >= m.reports;
}

const unreachedNote: Label = "This can be a bad internet route, which isn't your fault. It can also be your server running out of connections. To check, run orien validator health on it.";

export interface HealthRow {
  label: Label; count: string; warn: boolean;
  /** Said on hover: the reports behind a count of miners. */
  hint?: { label: Template; values: string[] };
  /** Said under it: what it can mean, and what to check. */
  note?: Label;
}

// Show partial failures even when the directory still allows staking. Only
// a validator's operator (`all`) sees how many miners can't reach it: that
// can be a bad route between them, no fault of the validator's, so its card
// leaves it out. The reports, one per share, are behind the count on hover.
export function healthRows(v?: Listed, all = false) {
  const rows: HealthRow[] = [];
  const show = (n: number) => n.toLocaleString();
  function count(label: Label, n: number, total: number, warn: boolean, more?: Pick<HealthRow, 'hint' | 'note'>) {
    if (counted(n, total)) rows.push({ label, count: show(n) + ' / ' + show(total), warn, ...more });
  }
  if (!v) return rows;
  const a = v.public_access, m = v.operator_reports;
  if (a?.tested) {
    if (all || a.answered < a.tested) count('External checks answered', a.answered, a.tested, a.answered < a.tested);
    if (a.current < a.answered) count('Up-to-date replies', a.current, a.answered, true);
  } else if (all) rows.push({ label: 'No recent external checks', count: '', warn: false });
  if (m && all) {
    const warn = minersWarn(m);
    if (byMiner(m)) {
      count("Miners who can't reach it", m.miners_against!, m.miners!, warn, {
        ...(counted(m.against, m.reports) && { hint: { label: 'Failed connections in {0} of {1} miner reports', values: [show(m.against), show(m.reports)] } }),
        ...(m.miners_against! > 0 && { note: unreachedNote }),
      });
    } else count('Miner reports of failed connections', m.against, m.reports, warn, m.against > 0 ? { note: unreachedNote } : undefined);
  }
  if (all && v.served && v.agreed != null) count('Checkpoint participation', v.agreed, v.served, false);
  return rows;
}

/** What a stopped validator means for the ORN someone has behind it. It has no {0} when nobody named the validator. */
export function stoppedLabel(why: 'left' | 'down' | undefined, named: boolean): Label {
  if (named) return why === 'left' ? '{0} is no longer a validator. Your ORN behind it has stopped earning. Unstake it to stake elsewhere.' : '{0} has been down for a day. Your ORN behind it has stopped earning. Unstake it to stake elsewhere.';
  return why === 'left' ? 'A validator you staked behind has left. Your ORN there has stopped earning. Unstake it to stake elsewhere.' : 'A validator you staked behind has been down for a day. Your ORN there has stopped earning. Unstake it to stake elsewhere.';
}

/** Updates a validator set up as the guide says, and starts it again. */
export const updateCommand = 'sudo -u orien /home/orien/.orien/bin/orien update && sudo systemctl restart orien-validator';

/** Compares two releases by their numbers: 1.9.0 is older than 1.13.2. */
function compareReleases(a: string, b: string): number {
  const [x, y] = [a, b].map(release => release.split('.').map(part => parseInt(part, 10) || 0)) as [number[], number[]];
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const difference = (x[i] ?? 0) - (y[i] ?? 0);
    if (difference) return difference;
  }
  return 0;
}

const needed = /^Your validator needs version (\d[\d.]*\d) first\./;
/** Whether more stake waits for the validator to be updated. */
export const outdated = (issue: string | null | undefined) => !!issue && needed.test(issue);

export interface VersionLine {
  label?: Label; values?: string[];
  /** The version it runs, where the sentence doesn't name it. */
  running?: string;
  /** Whether to show the command that updates it. */
  command?: boolean;
}

/** What to say about the version this wallet's validator runs. Undefined until something is known. */
export function versionLine(own: OwnNode | null | undefined, listed?: Listed, newestSeen?: string | null): VersionLine | undefined {
  const running = own?.release ?? listed?.release ?? undefined;
  const wanted = needed.exec(own?.issue ?? '')?.[1];
  const newest = [newestSeen, wanted].filter(release => !!release).reduce<string | undefined>((most, release) =>
    !most || compareReleases(release!, most) > 0 ? release! : most, undefined);
  const unsaid: VersionLine = { label: "Most validators update themselves. If yours doesn't, run this on its server:", command: true };
  if (!running) return wanted ? unsaid : own ? { label: "Your validator isn't answering right now." } : undefined;
  if (!newest) return { running };
  if (compareReleases(running, newest) >= 0) return { label: 'Version {0}, up to date', values: [running] };
  // Without the validator's own answer, whether it updates itself isn't known yet.
  if (!own) return { running };
  if (own.updates_itself === null) return { ...unsaid, running };
  if (!own.updates_itself) return { label: 'Version {0}. Update needed.', values: [running], command: true };
  // Orien Network fails this check once the newest release has been out for a day.
  const late = !!listed?.release && listed.checks.some(check => check.id === 'current' && !check.ok);
  return late ? { label: 'Yours should have updated by now.', running, command: true }
    : { label: 'Version {0} is out. Yours will update itself soon.', values: [newest] };
}

export function website(listed: Listed | undefined): string | null {
  const url = listed?.own_page ? listed.profile?.website : null;
  return url && /^https:\/\/[^\s"'<>]+$/.test(url) ? url : null;
}
export const site = (url: string) => url.replace(/^https:\/\/(www\.)?/, '').replace(/[/?#].*$/, '');
