import type { Directory, Listed, Staking, Stakes } from '../services/staking.ts';

// Synthetic validators for the stand-alone preview. Nothing is signed or sent.
const unit = 1_000_000_000n;
const id = (n: number) => n === 1 ? 'sample-orn-northstar-e74a1ba8' : String(n).repeat(64).slice(0, 64);
export function sampleStakes(): Stakes {
  const check = (ok: boolean, name: string) => ({ id: name, ok, says: ok ? 'ok' : 'Not meeting this check.' });
  const all = ['reachable', 'agreeing', 'current', 'chosen', 'room', 'named', 'priced', 'steady'];
  const make = (n: number, name: string, bio: string, stake: bigint, broken?: string): Listed => ({
    account: id(n), address: '', own_stake: String(stake * unit), staked_behind: String(stake * 4n * unit), backers: n * 7,
    room: String(1000n * unit), commission_percent: String(3 + n), commission_set: true, raise: null,
    profile: { name, bio }, own_page: true, operator: { name: 'Operator ' + n },
    checks: all.map(c => check(c !== broken, c)), stakeable: !broken,
  });
  const listed = [
    make(1, 'Northstar Node', 'Runs in Helsinki on dedicated hardware, watched day and night.', 20_000n),
    make(2, 'Harbor Stake', 'A small team that has run validators since the first week.', 9_000n),
    make(3, 'Lowland', '', 2_000n, 'reachable'),
  ];
  const dir: Directory = { epoch: 812, open: true, validators: listed };
  const now: Staking = {
    open: true, opens_at: null, epoch: 812, agreed: true, address: '', staked: '1,250', coming: '100',
    behind: [{ validator: id(1), amount: '1,250', plain: String(1250n * unit), fresh: null }],
    returning: [{ validator: id(2), amount: '100', hours: 118 }], validators: [], own: null, own_stake: null,
    rate_set: true, fee: '0.01', least: '10', most_validators: 4, wait_hours: 168, raise_hours: 168,
    weight_cap: 5, most_commission: '20',
  };
  return {
    async now() { return now; },
    async validators() { return dir; },
    async check() { return { caution: null, fee: '0.01' }; },
    async send() { throw 'Preview only. Nothing is staked here.'; },
  };
}
