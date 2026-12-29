import assert from 'node:assert/strict';
import test from 'node:test';
import { ReactionTaps, withReaction, type TapChip } from '../src/services/reactionTaps.ts';

/** A Market whose answers wait until the test lets them go. */
function market(on = false) {
  const waiting: { resolve: (answer: { on: boolean }) => void; reject: (error: unknown) => void }[] = [];
  return {
    sent: 0, get on() { return on; },
    send() { this.sent++; return new Promise<{ on: boolean }>((resolve, reject) => waiting.push({ resolve, reject })); },
    async answer() { on = !on; waiting.shift()!.resolve({ on }); await new Promise(setImmediate); },
    async refuse(error: unknown) { waiting.shift()!.reject(error); await new Promise(setImmediate); },
  };
}
const fire = (count: number, me: boolean): TapChip[] => [{ emoji: '🔥', count, me }];

test('chips gain and lose your reaction, and nobody else\'s', () => {
  assert.deepEqual(withReaction([], '🔥', true, 'Ana'), [{ emoji: '🔥', count: 1, me: true, names: ['Ana'] }]);
  assert.deepEqual(withReaction(fire(1, true), '🔥', false), []);
  assert.deepEqual(withReaction([{ emoji: '🔥', count: 2, me: true, names: ['Ana', 'Sam'] }], '🔥', false, 'Ana'),
    [{ emoji: '🔥', count: 1, me: false, names: ['Sam'] }]);
  const same = fire(3, true);
  assert.equal(withReaction(same, '🔥', true), same);
  const stays = [{ emoji: '🔥', count: 1, me: true, super_me: true }];
  assert.equal(withReaction(stays, '🔥', false), stays);
});

test('a tap shows at once and outlives reads asked for before the answer', async () => {
  let now = 100;
  const taps = new ReactionTaps(() => now), server = market();
  const run = taps.tap(1, '🔥', fire(2, false), () => server.send());
  assert.deepEqual(taps.show(1, fire(2, false)), fire(3, true));
  assert.deepEqual(taps.show(2, fire(2, false)), fire(2, false), 'another message is untouched');
  // A read lands midway, already counting it: not counted twice.
  taps.landed(105, () => fire(3, true));
  assert.deepEqual(taps.show(1, fire(3, true)), fire(3, true));
  now = 110;
  await server.answer();
  await run;
  taps.landed(105, () => fire(2, false));
  assert.deepEqual(taps.show(1, fire(2, false)), fire(3, true), 'a stale read can\'t take it back');
  taps.landed(120, () => fire(3, true));
  assert.deepEqual(taps.show(1, fire(2, false)), fire(2, false), 'after a fresh read, the Market is trusted');
});

test('a refusal takes back only that reaction', async () => {
  const taps = new ReactionTaps(), good = market(), bad = market();
  const kept = taps.tap(1, '👏', [], () => good.send());
  const refused = assert.rejects(taps.tap(1, '🔥', fire(2, false), () => bad.send())!, /no/);
  await bad.refuse(new Error('no'));
  await refused;
  assert.deepEqual(taps.show(1, fire(2, false)), [...fire(2, false), { emoji: '👏', count: 1, me: true }]);
  await good.answer();
  await kept;
});

test('quick taps go out one at a time and end where the person did', async () => {
  const taps = new ReactionTaps(), server = market();
  const send = () => server.send();
  const run = taps.tap(1, '🔥', [], send);
  assert.equal(taps.tap(1, '🔥', [], send), undefined);
  assert.deepEqual(taps.show(1, []), []);
  assert.equal(server.sent, 1);
  await server.answer();
  assert.equal(server.sent, 2, 'the second tap follows the first');
  await server.answer();
  await run;
  assert.equal(server.on, false);
  // Three taps: on, off, on needs only the first.
  const again = taps.tap(1, '🔥', [], send);
  taps.tap(1, '🔥', [], send);
  taps.tap(1, '🔥', [], send);
  await server.answer();
  await again;
  assert.equal(server.sent, 3);
  assert.deepEqual(taps.show(1, []), [{ emoji: '🔥', count: 1, me: true }]);
});

test('a second send that fails goes back to the Market\'s last answer', async () => {
  const taps = new ReactionTaps(), server = market();
  const run = assert.rejects(taps.tap(1, '🔥', [], () => server.send())!);
  taps.tap(1, '🔥', [], () => server.send());
  await server.answer();
  await server.refuse(new Error('offline'));
  await run;
  assert.deepEqual(taps.show(1, []), [{ emoji: '🔥', count: 1, me: true }]);
});

test('an out-of-date chat still ends as tapped', async () => {
  // Already reacted from another device: the first flip takes it off.
  const taps = new ReactionTaps(), server = market(true);
  const run = taps.tap(1, '🔥', [], () => server.send());
  await server.answer();
  await server.answer();
  await run;
  assert.equal(server.on, true);
});
