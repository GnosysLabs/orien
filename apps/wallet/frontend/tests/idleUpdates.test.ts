import assert from 'node:assert/strict';
import { test } from 'node:test';
import { updateSchedule } from '../src/desktop/idleUpdates.ts';

const minute = 60_000;

test('an untouched launch can install right away', async () => {
  let installs = 0;
  const schedule = updateSchedule(() => 0, () => false, async () => true, async () => { installs++; });
  await schedule.tick();
  assert.equal(installs, 1);
});

test('initial focus and pointer movement do not cancel a signed startup update', async () => {
  let installs = 0;
  const schedule = updateSchedule(() => 0, () => false, async () => true, async () => { installs++; });
  const check = schedule.tick();
  schedule.input('focus');
  schedule.input('pointermove');
  await check;
  assert.equal(installs, 1);
});

test('a fast download waits for startup and rechecks user activity and blockers', async () => {
  for (const state of ['ready', 'clicked', 'busy', 'stopped']) {
    let loaded = false;
    let installs = 0;
    let finish!: () => void;
    const startup = new Promise<void>(resolve => { finish = resolve; });
    const schedule = updateSchedule(() => 0, () => !loaded || state === 'busy',
      async () => true, async () => { installs++; }, startup);
    const check = schedule.tick();
    await Promise.resolve();
    assert.equal(installs, 0);
    if (state === 'clicked') schedule.input('pointerdown');
    if (state === 'stopped') schedule.stop();
    loaded = true;
    finish();
    await check;
    assert.equal(installs, state === 'ready' ? 1 : 0, state);
  }
});

test('activity during a download and later input each restart the ten-minute delay', async () => {
  let now = 0;
  let installs = 0;
  let checks = 0;
  let busy = false;
  const schedule = updateSchedule(() => now, () => busy, async () => {
    checks++;
    schedule.input();
    return true;
  }, async () => { installs++; });
  await schedule.tick();
  now = 5 * minute;
  schedule.input();
  now += 10 * minute - 1;
  await schedule.tick();
  assert.equal(installs, 0);
  now++;
  busy = true;
  await schedule.tick();
  assert.equal(installs, 0);
  busy = false;
  now += minute;
  await schedule.tick();
  assert.equal(installs, 1);
  assert.equal(checks, 1);
});

test('a release published after launch is picked up at ten minutes idle', async () => {
  let now = 0;
  let installs = 0;
  const schedule = updateSchedule(() => now, () => false, async () => now > 0, async () => { installs++; });
  await schedule.tick();
  now = 10 * minute - 1;
  await schedule.tick();
  assert.equal(installs, 0);
  now++;
  await schedule.tick();
  assert.equal(installs, 1);
});

test('without an available update, poll hourly while idle and stop on teardown', async () => {
  let now = 0;
  let checks = 0;
  let installs = 0;
  const schedule = updateSchedule(() => now, () => false, async () => { checks++; return false; },
    async () => { installs++; });
  for (now = 0; now <= 70 * minute; now += minute) await schedule.tick();
  schedule.stop();
  now += 60 * minute;
  await schedule.tick();
  assert.equal(checks, 3);
  assert.equal(installs, 0);
});
