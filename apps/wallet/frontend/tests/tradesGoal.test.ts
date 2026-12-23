import assert from 'node:assert/strict';
import { test } from 'node:test';
import { goalSize } from '../src/features/exchange/goalSize.ts';
import { labels } from '../src/labels.ts';
import { filled, goalReasons, parseGoal, tradeAt } from '../src/services/goal.ts';

const answer = (more: Record<string, unknown> = {}) => ({
  on: true, goal: 3, reward: 10, min_lamports: 50_000_000, count: 2,
  trades: [{ orn: 220_000_000_000, lamports: 853_600_000, at: 1_797_960_000 }, { orn: 5e11, lamports: 2e9, at: 1_797_963_000 }],
  met: false, streak: 3, week: [false, false, false, true, true, true, false], ends: 1_797_984_000, now: 1_797_970_000,
  signed_in: true, claimed: false, can_claim: false, reason: null, ...more,
});

test('the day’s goal is read as the Market tells it', () => {
  const goal = parseGoal(answer())!;
  assert.deepEqual([goal.on, goal.goal, goal.reward, goal.min, goal.count, goal.met, goal.streak], [true, 3, 10, 0.05, 2, false, 3]);
  assert.deepEqual(goal.trades[0], { orn: 220, sol: 0.8536, at: 1_797_960_000 });
  assert.equal(filled(goal), 2);
  assert.equal(parseGoal(answer({ on: false }))!.on, false);
});

test('anything that is not the goal is refused, so the last known one stays', () => {
  for (const value of [null, undefined, '', 'Not found', [], {}, { swaps: [] }, { error: 'no' },
    answer({ on: 'yes' }), answer({ goal: 0 }), answer({ goal: -3 }), answer({ goal: '3' }), answer({ goal: 1e9 }), answer({ reward: null }), answer({ now: NaN })])
    assert.equal(parseGoal(value), null, JSON.stringify(value));
});

test('damaged details do no harm', () => {
  const goal = parseGoal(answer({ trades: [null, 7, { orn: 'x', lamports: 1, at: 1 }, { orn: 1e9, lamports: 1e9, at: 9 }, { orn: 2e9, lamports: 1e9, at: 5 }],
    count: undefined, week: [true, 'true'], streak: null, ends: 0, reason: 'Sign in to claim', can_claim: true, claimed: true }))!;
  assert.deepEqual(goal.trades.map(t => t.at), [5, 9]);
  assert.equal(goal.count, 2);
  assert.deepEqual(goal.week, [false, false, false, false, false, true, false]);
  assert.equal(goal.streak, 0);
  assert.equal(goal.ends, 1_797_984_000);
  // Nothing to claim, and no reason to give, before the goal is met.
  assert.deepEqual([goal.claimed, goal.canClaim, goal.reason], [false, false, null]);
});

test('once met every circle is filled, and only one claim is left', () => {
  const met = parseGoal(answer({ met: true, count: 5, streak: 4, can_claim: true }))!;
  assert.deepEqual([filled(met), met.count, met.canClaim], [3, 5, true]);
  assert.equal(filled(parseGoal(answer({ met: true, count: 2 }))!), 3);
  const claimed = parseGoal(answer({ met: true, claimed: true, can_claim: true, reason: 'Sign in to claim' }))!;
  assert.deepEqual([claimed.claimed, claimed.canClaim, claimed.reason], [true, false, null]);
  assert.equal(parseGoal(answer({ met: true, reason: goalReasons[1] }))!.reason, 'Verify a wallet to claim');
});

test('on a busy day the circles still name their own trades', () => {
  const trades = Array.from({ length: 60 }, (_, i) => ({ orn: 1e9 * (i + 5), lamports: 1e9, at: 1_797_960_000 + i }));
  const goal = parseGoal(answer({ goal: 50, count: 64, trades }))!;
  assert.equal(tradeAt(goal, 3), undefined);
  assert.equal(tradeAt(goal, 4)!.orn, 5);
  assert.equal(tradeAt(goal, 49)!.orn, 50);
});

test('every reason not to claim is a label', () => {
  const known = new Set<string>(labels);
  for (const reason of goalReasons) assert.ok(known.has(reason), reason);
});

const english = { count: 28, streak: 28, prize: 136 };
const russian = { count: 28, streak: 28, prize: 172 };
const taken = (size: ReturnType<typeof goalSize>, n: number, p: typeof english) =>
  n * size.dot + (n - 1) * size.gap + p.count + p.prize + 28 + (size.flame ? p.streak + 14 : 0);

test('the last circle ends the line', () => {
  // Two gaps for three circles, so they fit with exactly that much room.
  const room = 24 + english.count + english.prize + 28 + 3 * 6 + 2 * 2.52;
  assert.equal(goalSize(room + .01, 3, english).dot, 6);
  assert.equal(goalSize(room - .01, 3, english).dot, 0);
});

test('circles shrink first, then the flame hides, then a ring stands in', () => {
  assert.deepEqual(goalSize(1000, 3, english), { flame: true, dot: 22, gap: 30 });
  const steps = Array.from({ length: 90 }, (_, i) => goalSize(1000 - i * 10, 25, english));
  // Never back to the flame, or from the ring to circles, on the way down.
  const flame = steps.map(s => s.flame), ring = steps.map(s => !s.dot);
  assert.ok(flame[0] && !flame.at(-1) && flame.indexOf(false) > flame.lastIndexOf(true));
  assert.ok(!ring[0] && ring.at(-1) && ring.indexOf(true) > ring.lastIndexOf(false));
  assert.ok(steps.some(s => s.flame && s.dot < 15), 'smaller circles before the flame goes');
});

test('nothing is wider than its room, in any language and for any goal', () => {
  for (const pieces of [english, russian]) for (const n of [1, 2, 3, 7, 12, 25, 50]) for (let width = 0; width < 1400; width += 7) {
    const size = goalSize(width, n, pieces);
    if (!size.dot) { assert.deepEqual(size, { flame: false, dot: 0, gap: 0 }); continue; }
    assert.ok(taken(size, n, pieces) <= width, `${n} circles in ${width}`);
    // One circle has no line, so no gap to keep.
    if (n > 1) assert.ok(size.gap >= 2.4 - 1e-9 && size.gap <= 30);
  }
  // Longer words take their room from the circles, not from themselves.
  assert.ok(goalSize(800, 25, russian).dot < goalSize(800, 25, english).dot);
});
