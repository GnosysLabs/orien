import type { Overview, CheckpointInfo } from './explorer.ts';
import type { Listed } from './staking.ts';

// What ORN staked behind a validator earn, by the network's own rules:
// `split` and `weight` in crates/ledger/src/delegation.rs, `chosen` in
// close.rs, and `weigh`, `cap` and `lift` in attendance.rs. Amounts are in
// whole ORN as plain numbers: these are estimates to read, never to sign.

/** Coins behind a validator count up to this many times its own stake. */
const WEIGHT_CAP = 20;
/** No staked validator votes, or earns, with more than an eighth. */
const MOST_SHARE = 8;
/** What the launch seats weigh together while nobody else stakes (web/public/network/genesis.json). */
const SEATS = 3_000_000;
/** The stakers' part of new ORN, for when no recent checkpoint says. */
const STAKERS_SHARE = 0.25;

export interface Stake { validator: string; amount: number }
/** Everything one wallet has staked, in units, and what that has earned it (null when that couldn't be read). */
export interface Held {
  behind: { validator: string; units: string }[];
  own: string;
  returning: { validator: string; units: string; hours: number }[];
  earned: string | null;
}
/** What each address has staked; null when it couldn't be read. */
export type Positions = Record<string, Held | null>;

export interface StakeLine { wallet: string; validator: string; units: bigint; /** The wallet's own validator. */ own: boolean }
export interface ReturnLine { wallet: string; validator: string; units: bigint; hours: number }
/** Every wallet's stakes in one list, biggest first, and what is coming back, soonest first. */
export function stakeLines(wallets: readonly { address: string; held: Held }[]): { stakes: StakeLine[]; returning: ReturnLine[] } {
  const stakes = wallets.flatMap(({ address: wallet, held }) => [
    ...BigInt(held.own) > 0n ? [{ wallet, validator: wallet, units: BigInt(held.own), own: true }] : [],
    ...held.behind.map(b => ({ wallet, validator: b.validator, units: BigInt(b.units), own: false })),
  ]);
  const returning = wallets.flatMap(({ address: wallet, held }) => held.returning.map(r => ({ wallet, ...r, units: BigInt(r.units) })));
  return { stakes: stakes.sort((a, b) => a.units < b.units ? 1 : a.units > b.units ? -1 : 0), returning: returning.sort((a, b) => a.hours - b.hours) };
}
/** The stakes a long list shows before it is opened: the 3 biggest and one's own validators. Up to 4 all show. */
export const topStakes = (stakes: readonly StakeLine[]) => stakes.length < 5 ? stakes : stakes.filter((s, i) => i < 3 || s.own);

/** What these wallets have staked, coming back and earned together, in units. */
export function sums(wallets: readonly string[], positions: Positions): { staked: bigint; coming: bigint; earned: bigint } {
  const total = { staked: 0n, coming: 0n, earned: 0n };
  for (const wallet of new Set(wallets)) {
    const held = positions[wallet];
    if (!held) continue;
    total.staked += held.behind.reduce((sum, b) => sum + BigInt(b.units), BigInt(held.own));
    total.coming += held.returning.reduce((sum, r) => sum + BigInt(r.units), 0n);
    total.earned += BigInt(held.earned ?? '0');
  }
  return total;
}

interface Member { account: string; own: number; behind: number; keeps: number; out: boolean }
export interface Pool {
  /** ORN an hour shared between everyone staking. */
  hourly: number;
  members: Member[];
  /** Launch validators in this hour's vote. They take weight, never pay. */
  seats: { out: boolean }[];
}
/** One hour's pay: what the operator gets for its own stake, its commission, and what one ORN behind it gets. */
export interface Pay { own: number; commission: number; each: number; full: boolean }

const coins = (units: string | null | undefined) => Number(units || 0) / 1e9;

/** What stakers share in an hour: the last checkpoint's part, of what is released now. */
function hourly(overview: Overview, last?: CheckpointInfo): number {
  const fees = coins(last?.rewards?.known ? last.rewards.fees : null), released = coins(last?.checkpoint.released);
  const part = released > 0 ? fees / released : 0;
  // An hour that paid nobody, or one with an unusual fee in it, says nothing about the next.
  return coins(overview.supply?.per_hour) * (part >= 0.01 && part <= 1 ? part : STAKERS_SHARE);
}

export function stakingPool(overview: Overview, listed: readonly Listed[], last?: CheckpointInfo): Pool | null {
  const pay = hourly(overview, last);
  if (!(pay > 0)) return null;
  const members: Member[] = [];
  for (const seat of overview.validators) {
    if (!seat.account) continue;
    const found = listed.find(v => v.account === seat.account);
    // One the directory leaves out still takes its part of the pay.
    members.push({
      account: seat.account, own: coins(found ? found.own_stake : seat.staked ?? seat.stake), behind: coins(found?.staked_behind),
      keeps: Number(found?.commission_percent ?? 50) / 100, out: !!seat.suspended,
    });
  }
  return { hourly: pay, members, seats: overview.validators.filter(v => !v.account).map(v => ({ out: !!v.suspended })) };
}

/** Lowers those marked to at most one part in `parts` of all the weight (`cap` in attendance.rs). */
function cap(weights: number[], marked: boolean[], parts: number) {
  const order = weights.map((_, i) => i).filter(i => marked[i]).sort((a, b) => weights[b]! - weights[a]!);
  let rest = weights.reduce((sum, w) => sum + w, 0);
  for (let k = 0; k <= order.length && k < parts; k++) {
    const level = rest / (parts - k);
    if (k === order.length || weights[order[k]!]! <= level) {
      for (const i of order.slice(0, k)) weights[i] = Math.min(weights[i]!, level);
      return;
    }
    rest -= weights[order[k]!]!;
  }
}

/** Raises those marked to at least one part in `parts` (`lift` in attendance.rs). */
function lift(weights: number[], marked: boolean[], parts: number) {
  const order = weights.map((_, i) => i).filter(i => marked[i]).sort((a, b) => weights[a]! - weights[b]!);
  if (!order.length || order.length >= parts) return;
  let rest = weights.reduce((sum, w) => sum + w, 0);
  if (weights[order[0]!]! * parts >= rest) return;
  for (let c = 1; c <= order.length; c++) {
    rest -= weights[order[c - 1]!]!;
    const level = rest / (parts - c);
    if (c === order.length || weights[order[c]!]! >= level) {
      for (const i of order.slice(0, c)) weights[i] = Math.max(weights[i]!, level);
      return;
    }
  }
}

/** What an hour pays at each validator, with `added` ORN more behind one of them. */
export function payouts(pool: Pool, added?: Stake): Map<string, Pay> {
  const members = pool.members.map(m => m.account === added?.validator ? { ...m, behind: m.behind + added.amount } : m);
  const wanted = members.map(m => m.own + Math.min(m.behind, m.own * WEIGHT_CAP));
  // The launch validators make room as real stake arrives.
  const left = Math.max(0, SEATS - wanted.reduce((sum, w) => sum + w, 0));
  const seats = pool.seats.length;
  const weights = [...pool.seats.map(s => s.out ? 0 : left / seats), ...wanted.map((w, i) => members[i]!.out ? 0 : w)];
  const seated = weights.map((_, i) => i < seats && !pool.seats[i]!.out);
  const staked = weights.map((_, i) => i >= seats && !members[i - seats]!.out);
  const voting = seated.includes(true);
  if (voting) lift(weights, seated, MOST_SHARE);
  const parts = voting ? MOST_SHARE : Math.min(MOST_SHARE, staked.filter(Boolean).length);
  if (parts > 0) cap(weights, staked, parts);
  const paid = weights.slice(seats);
  const total = paid.reduce((sum, w) => sum + w, 0);
  return new Map(members.map((m, i) => {
    const weight = paid[i]!;
    const share = total > 0 ? pool.hourly * weight / total : 0;
    const theirs = weight > 0 ? share * Math.min(Math.max(0, weight - m.own), m.behind) / weight : 0;
    return [m.account, {
      own: share - theirs, commission: theirs * m.keeps,
      each: m.behind > 0 ? theirs * (1 - m.keeps) / m.behind : 0,
      full: weight > 0 && weight < (m.own + m.behind) * (1 - 1e-9),
    }];
  }));
}

/** What `amount` ORN newly staked behind `validator` would earn in an hour; null when it isn't in this hour's vote. */
export function estimate(pool: Pool, validator: string, amount: number): { hourly: number; full: boolean } | null {
  const pay = payouts(pool, { validator, amount }).get(validator);
  return pay ? { hourly: pay.each * amount, full: pay.full } : null;
}

export interface Holding {
  wallet: string; validator: string; amount: number; hourly: number;
  /** What the ORN are: staked behind someone's validator, the validator's own stake, or its commission. */
  kind: 'behind' | 'own' | 'commission';
}

/** Everything these wallets have staked and what each part earns in an hour, the largest earner first. */
export function holdings(pool: Pool, listed: readonly Listed[], wallets: readonly string[], positions: Positions): Holding[] {
  const pays = payouts(pool);
  const rows: Holding[] = [];
  for (const wallet of new Set(wallets)) {
    for (const { validator, units } of positions[wallet]?.behind ?? []) {
      const amount = coins(units);
      if (amount > 0) rows.push({ wallet, validator, amount, hourly: amount * (pays.get(validator)?.each ?? 0), kind: 'behind' });
    }
    const run = listed.find(v => v.account === wallet), pay = pays.get(wallet);
    if (!run || !(coins(run.own_stake) > 0)) continue;
    rows.push({ wallet, validator: wallet, amount: coins(run.own_stake), hourly: pay?.own ?? 0, kind: 'own' });
    if (coins(run.staked_behind) > 0) rows.push({ wallet, validator: wallet, amount: coins(run.staked_behind), hourly: pay?.commission ?? 0, kind: 'commission' });
  }
  return rows.sort((a, b) => b.hourly - a.hourly);
}

export const spans = [['Per day', 24], ['Per week', 24 * 7], ['Per month', 24 * 30]] as const;
