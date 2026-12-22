/** One finished trade that counted today. ORN and SOL in whole coins, `at` in unix seconds. */
export interface GoalTrade { orn: number; sol: number; at: number }
/** The day's shared trades goal, as the Market's `swaps/goal` tells it. Times are unix seconds on the Market's clock. */
export interface Goal {
  on: boolean;
  /** Circles to draw, and whole Rays each. Once met, what it was met with. */
  goal: number; reward: number;
  /** The smallest trade that counts, in SOL. */
  min: number;
  /** Trades counted today, which can pass the goal, and the newest of them, oldest first. */
  count: number; trades: GoalTrade[];
  met: boolean;
  /** Days in a row met, today included once met. */
  streak: number;
  /** The last seven UTC days, today last. */
  week: boolean[];
  ends: number; now: number;
  claimed: boolean; canClaim: boolean;
  /** Why this account can't claim although the goal is met: one of `goalReasons`. */
  reason: string | null;
}

/** Every reason the Market gives, in its own English. Each is a label. */
export const goalReasons = [
  'Sign in to claim',
  'Verify a wallet to claim',
  'Someone on this connection has already claimed today',
  "This account can't claim right now",
] as const;

const DAY = 86_400;
const count = (value: unknown) => typeof value === 'number' && Number.isFinite(value) && value > 0 ? Math.floor(value) : 0;

/** The Market's answer, or null when it isn't one (a Market without the goal, a gateway's page). */
export function parseGoal(value: unknown): Goal | null {
  if (!value || typeof value !== 'object') return null;
  const v = value as Record<string, unknown>;
  const goal = count(v.goal), reward = count(v.reward), now = count(v.now);
  if (typeof v.on !== 'boolean' || !goal || goal > 1000 || !reward || !now) return null;
  const trades = (Array.isArray(v.trades) ? v.trades : []).flatMap((t: Record<string, unknown> | null) => {
    const orn = Number(t?.orn), lamports = Number(t?.lamports), at = count(t?.at);
    return orn > 0 && lamports > 0 && Number.isFinite(orn + lamports) && at ? [{ orn: orn / 1e9, sol: lamports / 1e9, at }] : [];
  }).sort((a, b) => a.at - b.at);
  const met = v.met === true;
  const week = Array.isArray(v.week) ? v.week.slice(-7).map(day => day === true) : [];
  while (week.length < 7) week.unshift(false);
  const claimed = met && v.claimed === true;
  return {
    on: v.on, goal, reward, min: count(v.min_lamports) / 1e9, trades, met, week, now, claimed,
    count: Math.max(count(v.count), trades.length),
    streak: Math.max(count(v.streak), met ? 1 : 0),
    // Without a usable end, the next UTC midnight.
    ends: count(v.ends) || (Math.floor(now / DAY) + 1) * DAY,
    canClaim: met && !claimed && v.can_claim === true,
    reason: met && !claimed && typeof v.reason === 'string' && v.reason.trim() ? v.reason : null,
  };
}

/** Circles to fill. Once met every circle is, whatever the count says. */
export const filled = (goal: Pick<Goal, 'goal' | 'count' | 'met'>) => goal.met ? goal.goal : Math.min(goal.count, goal.goal);

/** The trade behind circle `i`: the Market sends only the newest, so on a busy day the first circles have none. */
export const tradeAt = (goal: Pick<Goal, 'count' | 'trades'>, i: number): GoalTrade | undefined =>
  goal.trades[i - (goal.count - goal.trades.length)];
