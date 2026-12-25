import type { Positions } from '../services/earnings.ts';
import { grouped, plain } from '../services/staking.ts';
import type { Directory, Listed, Staking, Stakes } from '../services/staking.ts';

// Synthetic validators for the stand-alone preview. Nothing is signed or sent.
const unit = 1_000_000_000n;
const id = (n: number) => n === 1 ? 'sample-orn-northstar-e74a1ba8' : String(n).repeat(64).slice(0, 64);
const mining = 'sample-mining-only';
/** The accounts of the sample validators, which the sample Explorer lists too. */
export const stakingSamples = [id(1), id(2), mining, id(3)];
/** With `operator`, the preview's Mining wallet runs a validator of its own (?stakes=operator); with `joining`, one staked this hour (?stakes=joining);
 *  with `many`, a validator and a long list of stakes (?stakes=many). */
export function sampleStakes(wallet = () => 'sample-main-only', operator = false, joining = false, many = false): Stakes {
  const check = (ok: boolean, name: string) => ({ id: name, ok, says: ok ? 'ok' : 'Not meeting this check.' });
  const all = ['reachable', 'agreeing', 'current', 'chosen', 'room', 'named', 'priced', 'steady'];
  const make = (n: number, name: string, bio: string, stake: bigint, broken?: string): Listed => ({
    account: id(n), address: '', own_stake: String(stake * unit), staked_behind: String(stake * 4n * unit), backers: n * 7,
    room: String(broken === 'room' ? 0n : 1000n * unit), commission_percent: String(3 + n), commission_set: true, raise: null,
    profile: { name, bio }, own_page: true, operator: { name: 'Operator ' + n },
    checks: all.map(c => check(c !== broken, c)), stakeable: !broken,
  });
  const listed = [
    make(1, 'Northstar Node', 'Runs in Helsinki on dedicated hardware, watched day and night.', 20_000n),
    make(2, 'Harbor Stake', 'A small team that has run validators since the first week.', 9_000n),
    make(3, 'Lowland', '', 2_000n, 'reachable'),
    make(5, 'Beacon', 'Earns the most a validator can.', 60_000n, 'room'),
  ];
  // One on its way in, one that keeps missing.
  const late = (v: Listed, served: number, agreed: number, says: string): Listed =>
    ({ ...v, served, agreed, checks: v.checks.map(c => c.id === 'agreeing' ? { ...c, says } : c) });
  listed.push(
    late(make(6, 'Strawberry Node', 'A dedicated, always-on Orien validator.', 10_000n, 'agreeing'), 1, 1,
      'New: it has been a validator for 1 checkpoint(s). It needs 3 to show it keeps up.'),
    late(make(7, 'Driftwood', '', 7_000n, 'agreeing'), 24, 13, 'Agreed on only 13 of its last 24 checkpoints. It is often offline or behind.'));
  if (operator || many) listed.push({ ...make(4, 'Riverbend', 'Two servers, one river.', 12_000n), account: mining });
  const dir: Directory = { epoch: 812, open: true, validators: listed };
  const none = { behind: [], own: '0', returning: [], earned: '0' };
  const held: Positions = {
    'sample-main-only': { ...none, behind: [{ validator: id(1), units: String(1250n * unit) }],
      returning: [{ validator: id(2), units: String(100n * unit), hours: 118 }], earned: String(148n * unit / 100n) },
    'sample-savings-only': { ...none, behind: [{ validator: id(2), units: String(4800n * unit) }, { validator: id(1), units: String(600n * unit) }],
      returning: [{ validator: id(1), units: String(250n * unit), hours: 30 }], earned: String(312n * unit) },
    'sample-laptop-only': { ...none, behind: [{ validator: id(2), units: String(21_000n * unit) }], earned: String(95n * unit) },
    ...operator && { [mining]: { ...none, own: String(12_000n * unit), earned: String(640n * unit) } },
  };
  if (many) {
    listed.push(...['Cedar', 'Tidewater', 'Moss & Stone', 'Kestrel'].map((name, i) => make(i + 10, name, '', 8_000n + BigInt(i) * 500n)));
    const behind = (...list: [number, bigint][]) => list.map(([n, amount]) => ({ validator: id(n), units: String(amount * unit) }));
    const returning = (...list: [number, bigint, number][]) => list.map(([n, amount, hours]) => ({ validator: id(n), units: String(amount * unit), hours }));
    Object.assign(held, {
      'sample-main-only': { ...none, behind: behind([1, 1250n], [10, 900n], [11, 640n], [12, 300n]), returning: returning([2, 100n, 118], [10, 400n, 160]), earned: String(148n * unit) },
      'sample-savings-only': { ...none, behind: behind([2, 4800n], [1, 600n], [13, 150n]), returning: returning([1, 250n, 30]), earned: String(312n * unit) },
      [mining]: { ...none, own: String(500n * unit), earned: String(640n * unit) },
    } satisfies Positions);
  }
  const now = (): Staking => {
    const mine = held[wallet()] ?? none, total = (list: { units: string }[]) => grouped(list.reduce((sum, x) => sum + BigInt(x.units), 0n));
    const fresh = joining && wallet() === mining;
    return {
      open: true, opens_at: null, epoch: 812, agreed: true, address: wallet(), staked: total(mine.behind), coming: total(mine.returning),
      behind: mine.behind.map(b => ({ validator: b.validator, amount: total([b]), plain: plain(BigInt(b.units)), fresh: null })),
      returning: mine.returning.map(r => ({ validator: r.validator, amount: total([r]), hours: r.hours })), validators: [], own: null,
      own_stake: fresh ? { validator: mining, amount: '10,000', plain: '10000', fresh: '10,000' } : null,
      rate_set: true, fee: '0.01', least: '10', most_validators: 4, wait_hours: 168, raise_hours: 168,
      weight_cap: 5, most_commission: '20',
    };
  };
  return {
    async now() { return now(); },
    async validators() { return dir; },
    async positions(addresses) {
      return Object.fromEntries(addresses.map(address => [address, held[address] ?? none]));
    },
    async check() { return { caution: null, fee: '0.01' }; },
    async send() { throw 'Preview only. Nothing is staked here.'; },
  };
}
