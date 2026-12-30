import type { AddressInfo, Checkpoint, ExplorerRead, Overview, Top } from '../services/explorer.ts';
import { official } from '../services/payments.ts';
import { stakingSamples } from './staking.ts';

type Entry = AddressInfo['activity'][number];

// Browser-only example data. Every address is deliberately invalid on Orien.
export function sampleExplorer(): ExplorerRead {
  const epoch = 4218;
  const started = Math.floor(Date.now() / 1000) - 1390;
  const address = (index: number) => 'sample-orn-' + (98103732 + index * 755863).toString(16).repeat(7);
  const units = (value: number) => String(BigInt(value) * 1000000000n);
  const counts = [64, 49, 71, 58, 69, 37, 25, 41, 28, 36, 63, 47, 60, 89, 72, 94, 106, 69, 81, 59, 43, 67, 82, 57];
  const validators = Array.from({ length: 16 }, (_, seat) => ({
    seat, name: 'Validator ' + (seat + 1), up: true, epoch, agreed: 24, of: 24,
    stake: units(25000 + 950 * seat), account: seat < 2 ? null : stakingSamples[seat - 2] ?? address(seat + 1),
    known_as: [null, null, 'Northstar', 'Cascade', 'Bear Creek', 'Solstice'][seat] ?? null,
  }));
  // One that fell behind: its stake is still there, its vote is not.
  Object.assign(validators[5]!, { epoch: epoch - 17, agreed: 7, stake: '1', staked: units(73600), suspended: true });
  function checkpoint(n: number): Checkpoint {
    return {
      epoch: n, payments: counts[n % counts.length]!, released: units(2500), time: started - (epoch - 1 - n) * 3600,
      agreed: validators.map(v => v.seat), of: validators.length, round: 0,
      state: 'sample-state-' + n, digest: 'sample-digest-' + n,
    };
  }
  const page = (before: number, limit: number) => Array.from({ length: Math.min(limit, before) }, (_, i) => checkpoint(before - 1 - i));
  const overview: Overview = {
    epoch, epoch_started: started, epoch_seconds: 3600, mining: 'RandomX', validators,
    checkpoints: page(epoch, 24),
    miners: { epoch: epoch - 1, last_hour: 125, last_day: 228, hours: 24 },
    hashrate: { epoch: epoch - 1, per_second: 3740000, hours: 6 },
    supply: { cap: units(100000000), released: units(10545000), per_hour: units(2500), in_wallets: units(10545000),
      staked: units(627000), stakers: 142, holding: 4821, holding_one: 3687, burned: '0' },
  };
  const top: Top = {
    epoch: epoch - 1, in_wallets: overview.supply!.in_wallets, holding: 4821,
    holders: Array.from({ length: 100 }, (_, i) => {
      const amount = Math.floor(635245 / (1 + i / 4));
      return { address: address(i), holds: units(amount), sent: 681 - i * 5, staked: validators[i - 1]?.stake ?? '0', share: amount / 10545000 };
    }),
  };
  const people: Record<string, { name: string; wallet_name?: string; picture?: string }> = {
    [address(0)]: { name: 'Alex Morgan', wallet_name: 'Main', picture: 'sky0' },
    [address(4)]: { name: 'River Chen' },
    [address(7)]: { name: 'Juniper', wallet_name: 'Mining' },
    [address(24)]: { name: 'Jules Park' },
  };
  const nicknames = new Map<string, string>();
  for (let i = 0; i < 125; i++) {
    const adjective = ['Swift', 'Quiet', 'Lunar', 'Brave', 'Misty'][i % 5];
    const color = ['Amber', 'Silver', 'Coral', 'Indigo', 'Golden'][(i * 2 + Math.floor(i / 5)) % 5];
    const animal = ['Falcon', 'Otter', 'Heron', 'Fox', 'Lynx'][(i * 3 + Math.floor(i / 25)) % 5];
    nicknames.set(address(i), `${adjective} ${color} ${animal}`);
  }
  const [envelope, wheel] = ['Orien Red Envelope', 'Orien Lucky Wheel'].map(name => Object.keys(official).find(a => official[a] === name)!);
  const one = (kind: Entry['kind'], amount: number, counterparty: string | null = null, note?: Entry['note']) =>
    ({ kind, amount: units(amount), counterparty, ...(note && { note }) });
  const kinds = [
    one('mined', 51), one('fees', 18, stakingSamples[0]!), one('sent', 375, address(24)), one('received', 40, address(7)),
    one('claimed', 1000, address(30)), one('sent', 600, address(31), 'sell'), one('refunded', 600, address(31)),
    one('sent', 215, address(32), 'sold'), one('received', 3, envelope), one('sent', 25, envelope), one('received', 7, wheel),
    one('unstaked', 5000, stakingSamples[0]!), one('fees', 4),
  ];
  return async query => {
    switch (query.kind) {
      case 'names': return {
        profiles: Object.fromEntries(query.addresses.filter(a => people[a]).map(a => [a, people[a]])),
        nicknames: Object.fromEntries(query.addresses.filter(a => !people[a]).map(a => [a, nicknames.get(a)])),
      };
      case 'overview': return overview;
      case 'top': return top;
      case 'checkpoints': return { checkpoints: page(query.before, 50), more: query.before > 50 };
      case 'checkpoint': {
        if (query.epoch >= epoch) throw 'not-found';
        return { checkpoint: checkpoint(query.epoch), latest: epoch - 1, previous: checkpoint(query.epoch - 1).digest,
          validators: validators.map(v => ({ ...v, agreed: true })),
          rewards: { known: true, math: 'RandomX', since: 0, harder: null, fees: units(1), mined: units(2500),
            miners: Array.from({ length: 125 }, (_, i) => ({ address: address(i), amount: units(20), part: .008 })),
            stakers: [{ address: address(4), amount: units(1) }] },
        };
      }
      case 'address': {
        if (!query.address.startsWith('sample-orn-')) throw 'not-found';
        const holder = top.holders.find(h => h.address === query.address);
        return { address: query.address, balance: holder?.holds ?? units(1520), staked: holder?.staked ?? '0',
          returning: '0', payments_made: holder?.sent ?? 1, more: false, since: 0, since_time: checkpoint(0).time,
          // One of every kind of transaction.
          activity: page(epoch, kinds.length).map((c, i) => ({ epoch: c.epoch, time: c.time, ...kinds[i]! })) };
      }
    }
  };
}
