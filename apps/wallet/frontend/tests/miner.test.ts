import assert from 'node:assert/strict';
import { test } from 'node:test';
import { sampleMiner } from '../src/preview/miner.ts';
import { checkFleet, checkView, estimate, lostRigs, machines, record, speed, matchesRig, unusedRigs, validCode, validThreads } from '../src/services/miner.ts';

test('start is explicit, tuning stays put and a wallet switch cannot redirect a job', async () => {
  let now = 0;
  let owner = 'sample-one';
  const miner = sampleMiner(() => owner, true, false, () => now);
  const initial = checkView(await miner.command({ kind: 'status' }));
  assert.equal(initial.status.running, false);
  assert.equal(initial.configured, false);
  assert.deepEqual((await miner.list!(false)).rigs, []);
  for (const threads of [0, -1, 1.3, 13, NaN, Infinity]) {
    assert.equal(validThreads(threads, 12), false);
    await assert.rejects(miner.command({ kind: 'start', threads }));
  }
  assert.equal((await miner.command({ kind: 'set', threads: 3 })).threads, 3);
  const starting = await miner.command({ kind: 'start', threads: 3 });
  assert.equal(starting.status.preparing, true);
  assert.equal(speed(starting.status), 0);
  owner = 'sample-two';
  now = 65000;
  const live = checkView(await miner.command({ kind: 'set', threads: 6 }));
  assert.equal(live.status.address, 'sample-one');
  assert.equal(live.seconds, 65);
  assert.equal(live.status.threads, 6);
  assert(speed(live.status) > 0);
  assert(live.status.taken <= live.status.found);
  await assert.rejects(miner.command({ kind: 'start', threads: 1 }));
  const stopped = await miner.command({ kind: 'stop' });
  assert.equal(stopped.status.running, false);
  assert.equal(stopped.threads, 6);
  assert.equal((await miner.command({ kind: 'start', threads: 6 })).status.address, owner);
  assert.throws(() => checkView({ ...live, threads: 0 }));
  assert.throws(() => checkView({ ...live, status: { ...live.status, address: null } }));
});

test('benchmark waits, follows its current count, restores on cancel and tunes on completion', async () => {
  let time = 0;
  const miner = sampleMiner(() => 'sample-wallet', true, false, () => time);
  const first = await miner.command({ kind: 'benchmark', start: true, threads: 5 });
  assert.equal(first.status.bench?.step, 0);
  time = 6000;
  const second = checkView(await miner.command({ kind: 'status' }));
  assert.equal(second.status.bench?.step, 2);
  assert.equal(second.status.threads, 4);
  const cancelled = await miner.command({ kind: 'cancel' });
  assert(cancelled.status.running);
  assert.equal(cancelled.status.threads, 5);
  assert.equal(cancelled.sweet, null);
  await miner.command({ kind: 'benchmark', start: false, threads: 5 });
  time += 16000;
  const result = checkView(await miner.command({ kind: 'status' }));
  assert.equal(result.status.bench, null);
  assert.equal(result.sweet?.threads, 8);
  assert.equal(result.threads, 8);
  assert.equal(result.status.threads, 8);
});

test('speed history drops old points, suppresses duplicate polls and stops counting during preparation', async () => {
  const { status } = await sampleMiner(() => 'sample', false, false).command({ kind: 'status' });
  const samples = record([], status, 0);
  assert.deepEqual(record(samples, status, 3999), samples);
  const waiting = record(samples, { ...status, preparing: true }, 4000);
  assert.equal(waiting[1]?.speed, 0);
  const stopped = record(waiting, { ...status, running: false }, 1800001);
  assert.deepEqual(stopped, [{ time: 4000, speed: 0 }, { time: 1800001, speed: 0 }]);
  assert.equal(estimate(0), undefined);
  assert.deepEqual(estimate(1.5), { value: 2, unit: 'shares' });
  assert.deepEqual(estimate(.75), { value: 1, unit: 'shares' });
  assert.deepEqual(estimate(.2), { value: 5, unit: 'h' });
  assert.deepEqual(estimate(1 / 48), { value: 2, unit: 'd' });
});

test('rigs leave the total only when the Market says so or stops answering, use the live machine and avoid counting duplicate wallet and CLI reports', async () => {
  const now = 1_800_000_000_000;
  const miner = sampleMiner(() => 'sample', false, false, () => now);
  const fleet = checkFleet(await miner.list!(false));
  const { status } = await miner.command({ kind: 'status' });
  const [local, remote] = fleet.rigs;
  assert(local && remote);
  // A window back from the background still has its last answer: nothing drops out before the next one.
  assert.equal(machines(fleet, status, now + 600_000).filter(r => r.mining).length, 2);
  assert(!lostRigs(undefined, now) && !lostRigs(now, now + 15_000) && lostRigs(now, now + 26_000));
  const old = machines(fleet, status, now, true);
  assert.equal(old.filter(r => r.mining).length, 1);
  assert.equal(old.find(r => r.mining)?.tries_per_second, status.tries_per_second);
  const both = [{ ...local, machine: 'same' }, { ...remote, machine: 'same' }];
  assert.deepEqual(machines({ ...fleet, rigs: both }, { ...status, running: false }, now).map(r => r.id), [remote.id]);
  const namesakes = [remote, { ...remote, id: 'other-id' }];
  assert.equal(machines({ ...fleet, rigs: namesakes }, status, now).length, 2);
  assert.throws(() => checkFleet({ ...fleet, rigs: [remote, remote] }));
});

test('pairing requires a signed-in viewer, safe code and explicit reveal', async () => {
  const miner = sampleMiner(() => 'sample', false, false);
  const initial = await miner.list!(false);
  assert.equal(initial.code, undefined);
  const code = (await miner.list!(true)).code;
  assert(validCode(code));
  assert(!validCode('AAAA-BBBB && whoami'));
  await assert.rejects(miner.edit!(2, { kind: 'rotate' }));
  await miner.edit!(1, { kind: 'rotate' });
  assert.notEqual((await miner.list!(true)).code, code);
  await miner.edit!(1, { kind: 'rename', id: 'rig', name: 'Studio 2' });
  assert((await miner.list!(false)).rigs.some(r => r.name === 'Studio 2'));
  await assert.rejects(miner.edit!(1, { kind: 'remove', id: 'local' }));
  await miner.edit!(1, { kind: 'remove', id: 'rig' });
  assert(!(await miner.list!(false)).rigs.some(r => r.id === 'rig'));
  const unavailable = sampleMiner(() => 'sample', false, true);
  await assert.rejects(unavailable.list!(true));
  await assert.rejects(unavailable.command({ kind: 'start', threads: 2 }));
  assert.equal((await unavailable.command({ kind: 'status' })).status.running, false);
});

test('separately paired miners on cloned hosts keep both speeds and go offline independently', () => {
  const now = 1_800_000_000_000;
  const first = { id: 'a', name: 'rental-a', kind: 'rig' as const, system: 'linux-x86_64', machine: 'a'.repeat(32),
    mining: true, online: true, threads: 256, last_seen: now / 1000 - 5, tries_per_second: 63750 };
  const second = { ...first, id: 'b', name: 'rental-b', last_seen: now / 1000, tries_per_second: 80680 };
  const app = { ...first, id: 'wallet', kind: 'app' as const, mining: false, tries_per_second: 0 };
  const fleet = { viewer: 1, this: null, wanted: 100, online_for: 20, rigs: [second, first, app] };
  const rows = machines(fleet, undefined, now);
  assert.deepEqual(rows.map(r => r.id), ['a', 'b']);
  assert.equal(rows.reduce((sum, r) => sum + r.tries_per_second, 0), 144430);
  const later = machines({ ...fleet, rigs: [second, { ...first, online: false }, app] }, undefined, now);
  assert.deepEqual(later.map(r => r.tries_per_second), [0, 80680]);
  assert.equal(machines({ ...fleet, rigs: [first, { ...second, name: first.name }] }, undefined, now).length, 2);
});

test('searching rigs takes every word, in any order, from the name, state and system', () => {
  const rig = { id: 'a', name: 'Golem 9950X 12', kind: 'rig' as const, system: 'linux-x86_64', version: '1.13.4',
    mining: false, online: false, threads: 0, last_seen: 5, tries_per_second: 0 };
  for (const query of ['golem', '9950x golem', 'GOL 12', 'offline golem', 'linux']) assert(matchesRig(rig, query, 'Offline'), query);
  for (const query of ['clore', 'golem 13', 'golem mining', 'mac']) assert(!matchesRig(rig, query, 'Offline'), query);
});

test('offline rigs are cleared together and online ones stay', async () => {
  const miner = sampleMiner(() => 'sample', true, false);
  assert.deepEqual(await miner.clear!(1, ['rig', 'local', 'other']), { removed: [], more: false });
  await assert.rejects(miner.clear!(2, []));
});

test('cleanup includes recently offline paired rigs and protects wallet devices and new pairings', () => {
  const now = 1_800_000_000_000;
  const rig = { id: 'old', name: 'Golem 9950X 1', kind: 'rig' as const, system: 'linux-x86_64', machine: 'a'.repeat(32),
    mining: false, online: false, threads: 0, last_seen: now / 1000 - 7200, tries_per_second: 0 };
  const mac = { ...rig, id: 'mac', name: 'MacBook Pro', kind: 'app' as const, system: 'macos-aarch64', machine: 'b'.repeat(32) };
  const rigs = [rig, mac,
    { ...rig, id: 'cloned', name: 'Golem 9950X 2' },
    { ...rig, id: 'mining', name: 'Clore 1', online: true, mining: true, last_seen: now / 1000 },
    { ...rig, id: 'quiet', name: 'Clore 2', last_seen: now / 1000 - 420 },
    { ...rig, id: 'new', name: 'Clore 3', last_seen: 0 },
    { ...mac, id: 'mac-cli', name: 'macbook', kind: 'rig' as const },
    { ...mac, id: 'mac-untagged', kind: 'rig' as const, machine: null }];
  const fleet = { viewer: 1, this: null, wanted: 100, online_for: 20, rigs };
  assert.deepEqual(unusedRigs(fleet).map(r => r.id), ['quiet', 'old', 'cloned']);
  const back = rigs.map(r => r.id === 'quiet' ? { ...r, online: true } : r);
  assert.deepEqual(unusedRigs({ ...fleet, this: 'cloned', rigs: back }).map(r => r.id), ['old']);
});
