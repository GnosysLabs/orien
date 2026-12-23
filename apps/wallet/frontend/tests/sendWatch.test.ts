import assert from 'node:assert/strict';
import test from 'node:test';
import { SendWatch } from '../src/features/looks/sendEffects.ts';

const T = 1_700_000_000_000;

test('opening a chat plays nothing, and a message that lands while it is open does', () => {
  const watch = new SendWatch();
  assert.equal(watch.saw('room', 90, T, T), undefined);
  assert.equal(watch.saw('room', 90, T + 4000, T + 4100), undefined);
  assert.equal(watch.saw('room', 92, T + 8000, T + 8100), 90);
  assert.equal(watch.saw('room', 92, T + 12_000, T + 12_100), undefined);
});

test('what came in while the app was away never plays, but the next message does', () => {
  const watch = new SendWatch();
  watch.saw('room', 90, T, T);
  watch.moved(T + 1000); // put away
  watch.moved(T + 3_600_000); // back an hour later
  // A read from before it went away answers late: it says nothing about now.
  assert.equal(watch.saw('room', 90, T + 900, T + 3_600_010), undefined);
  assert.equal(watch.saw('room', 95, T + 3_600_050, T + 3_600_300), undefined);
  assert.equal(watch.saw('room', 96, T + 3_604_050, T + 3_604_300), 95);
});

test('a phone that slept without saying so, or had no network, plays nothing from then', () => {
  const asleep = new SendWatch();
  asleep.saw('c5', 10, T, T);
  assert.equal(asleep.saw('c5', 12, T + 600_000, T + 600_200), undefined);
  // The read was asked for just before it slept, and answered after.
  const between = new SendWatch();
  between.saw('c5', 10, T, T);
  assert.equal(between.saw('c5', 12, T + 4000, T + 600_000), undefined);
  assert.equal(between.saw('c5', 13, T + 601_000, T + 601_200), undefined);
  assert.equal(between.saw('c5', 14, T + 605_000, T + 605_200), 13);
});

test('another chat starts afresh, and a removed newest message brings nothing back', () => {
  const watch = new SendWatch();
  watch.saw('room', 90, T, T);
  assert.equal(watch.saw('g7', 400, T + 4000, T + 4000), undefined);
  assert.equal(watch.saw('g7', 398, T + 8000, T + 8000), undefined);
  assert.equal(watch.saw('g7', 400, T + 12_000, T + 12_000), undefined);
  assert.equal(watch.saw('g7', 401, T + 16_000, T + 16_000), 400);
});
