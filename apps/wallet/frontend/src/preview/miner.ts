import { validThreads, type Miner, type MinerView, type Rig } from '../services/miner.ts';

// Synthetic, clock-driven samples. No timers, networking, native access or
// saved addresses. The same simulated machine survives preview wallet changes.
export function sampleMiner(owner: () => string, empty: boolean, waiting: boolean, clock = Date.now): Miner {
  const initial = clock();
  const running = !empty && !waiting;
  const cores = 12;
  let started = initial - 1_380_000;
  let benchmark: number | undefined;
  let threads = running ? 8 : 6;
  let configured = running;
  let sweet: MinerView['sweet'] = running ? { cores, threads: 8, tries_per_second: 8420 } : null;
  const status: MinerView['status'] = {
    running, address: running ? owner() : null, cores, threads, epoch: null, one_in: null,
    tries_per_second: 0, found: 0, taken: 0, preparing: false, light: false, large_pages: false,
    problem: null, bench: null,
  };
  const rate = (n: number, time: number) => Math.round(Math.min(n, 8) * 1052.5 *
    (1 + .034 * Math.sin(time / 21500) + .025 * Math.sin(time / 5300)));
  const history = running ? Array.from({ length: 139 }, (_, i) => {
    const time = started + i * 10_000;
    return { time, speed: i < 4 ? 0 : rate(i < 27 ? 5 : 8, time) };
  }) : [];
  let code = 'DEMX-2345';
  const rigs: Rig[] = empty ? [] : [
    { id: 'local', name: 'This computer', kind: 'app', system: 'macos-arm64', online: true, mining: running, threads, tries_per_second: 8420, last_seen: initial / 1000 },
    { id: 'rig', name: 'Studio', kind: 'rig', system: 'linux-x86_64', version: '1.11', online: true, mining: true, threads: 6, tries_per_second: 5260, last_seen: initial / 1000 },
    { id: 'other', name: 'Laptop', kind: 'app', system: 'windows-x86_64', online: false, mining: false, threads: 0, tries_per_second: 0, last_seen: initial / 1000 - 3400 },
  ];

  // ?rentals=30 adds rented rigs that stopped hours ago.
  const rentals = typeof location === 'undefined' || empty ? 0 : Number(new URLSearchParams(location.search).get('rentals')) || 0;
  for (let i = 1; i <= rentals; i++) {
    rigs.push({ id: 'rental-' + i, name: (i % 3 ? 'Golem 9950X ' : 'Clore ') + i, kind: 'rig', system: 'linux-x86_64', version: '1.13.4',
      online: false, mining: false, threads: 32, tries_per_second: 0, last_seen: initial / 1000 - 7200 - i * 900 });
  }

  return {
    history,
    async command(action) {
      const now = clock();
      if ('threads' in action && !validThreads(action.threads, cores)) throw 'invalid';
      if (action.kind === 'start' || (action.kind === 'benchmark' && action.start)) {
        if (waiting) throw 'unavailable';
        if (status.running) throw 'changed';
        status.running = true;
        status.address = owner();
        started = now;
        if (!rigs.some(r => r.id === 'local')) {
          rigs.push({ id: 'local', name: 'This computer', kind: 'app', system: 'macos-arm64', online: true,
            mining: false, threads, tries_per_second: 0, last_seen: now / 1000 });
        }
      }
      if ('threads' in action) {
        threads = action.threads;
        configured = true;
      }
      if (action.kind === 'benchmark') benchmark = Math.max(started + 2500, now);
      if (action.kind === 'stop') {
        status.running = false;
        status.address = null;
      }
      if (action.kind === 'cancel' || action.kind === 'stop') benchmark = undefined;
      const seconds = status.running ? Math.floor((now - started) / 1000) : 0;
      status.preparing = status.running && seconds < 3;
      status.bench = null;
      if (benchmark !== undefined) {
        const step = Math.max(0, Math.floor((now - benchmark) / 2500) + 1);
        if (step <= 6) status.bench = { step, steps: 6, threads: step * 2 };
        else {
          threads = 8;
          benchmark = undefined;
          sweet = { cores, threads, tries_per_second: 8420 };
        }
      }
      status.threads = status.bench?.threads || threads;
      status.epoch = status.running ? 4218 : null;
      status.one_in = status.running ? 269280 : null;
      status.tries_per_second = status.running && !status.preparing ? rate(status.threads, now) : 0;
      status.found = Math.floor(seconds / 32);
      status.taken = Math.floor(status.found * .97);
      return { status: { ...status }, threads, seconds, sweet, configured };
    },
    async list(pairing) {
      if (waiting) throw 'signed-out';
      return {
        viewer: 1, this: 'local', wanted: 50000, online_for: 20, code: pairing ? code : undefined,
        rigs: rigs.map(r => ({ ...r, last_seen: r.online ? Math.floor(clock() / 1000) : r.last_seen })),
      };
    },
    async edit(viewer, change) {
      if (viewer !== 1) throw 'account-changed';
      if (change.kind === 'rotate') {
        code = code === 'TEST-2345' ? 'TEST-6789' : 'TEST-2345';
        return;
      }
      const rig = rigs.find(r => r.id === change.id);
      if (!rig) throw 'not-found';
      if (change.kind === 'rename') rig.name = change.name;
      else if (rig.kind !== 'app' || !rig.online) rigs.splice(rigs.indexOf(rig), 1);
      else throw 'refused';
    },
    async clear(viewer, ids) {
      if (viewer !== 1) throw 'account-changed';
      const removed = rigs.filter(r => r.kind === 'rig' && !r.online && ids.includes(r.id)).map(r => r.id);
      for (const id of removed) rigs.splice(rigs.findIndex(r => r.id === id), 1);
      return { removed, more: false };
    },
  };
}
