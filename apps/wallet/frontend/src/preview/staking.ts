import type { Positions } from '../services/earnings.ts';
import { grouped, plain, toUnits } from '../services/staking.ts';
import type { Directory, Listed, OwnNode, Page, Staking, Stakes } from '../services/staking.ts';

// Synthetic validators for the stand-alone preview. Nothing is signed or sent.
const unit = 1_000_000_000n;
const id = (n: number) => n === 1 ? 'sample-orn-northstar-e74a1ba8' : String(n).repeat(64).slice(0, 64);
const mining = 'sample-mining-only';
/** The accounts of the sample validators, which the sample Explorer lists too. */
export const stakingSamples = [id(1), id(2), mining, id(3)];
/** What the operator's own validator says: up to date, from before 1.13.2, updating itself, a day late with that, updated by hand, or no answer. */
const nodes = {
  ready: { release: '1.13.2', updates_itself: true, issue: null },
  old: { release: '1.13.1', updates_itself: null, issue: "Your validator needs version 1.13.2 first. It's on 1.13.1." },
  updating: { release: '1.13.2', updates_itself: true, issue: null },
  late: { release: '1.13.2', updates_itself: true, issue: null },
  manual: { release: '1.13.2', updates_itself: false, issue: null },
  offline: { release: null, updates_itself: null, issue: "Your validator isn't answering right now." },
} satisfies Record<string, OwnNode>;
export type SampleNode = keyof typeof nodes;
/** The operator's validator named in the address: ?stakes=operator, or ?stakes=operator-old and so on. */
export function sampleNode(stakes: string | null): SampleNode | undefined {
  const [kind, node = 'ready'] = stakes?.split('-') ?? [];
  return kind === 'operator' && node in nodes ? node as SampleNode : undefined;
}
/** With `operator`, the preview's Mining wallet runs a validator of its own; with `joining`, one staked this hour (?stakes=joining);
 *  with `many`, a validator and a long list of stakes (?stakes=many). */
export function sampleStakes(wallet = () => 'sample-main-only', operator?: SampleNode, joining = false, many = false): Stakes {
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
    { ...make(8, 'Vanguard', 'Leading the way, securing the network.', 13_000n, 'steady'), raise: { from_epoch: 812 + 144, percent: '20' } },
  ];
  // One on its way in, one that keeps missing.
  const late = (v: Listed, served: number, agreed: number, says: string): Listed =>
    ({ ...v, served, agreed, checks: v.checks.map(c => c.id === 'agreeing' ? { ...c, says } : c) });
  listed.push(
    late(make(6, 'Strawberry Node', 'A dedicated, always-on Orien validator.', 10_000n, 'agreeing'), 1, 1,
      'New: it has been a validator for 1 checkpoint(s). It needs 3 to show it keeps up.'),
    late(make(7, 'Driftwood', '', 7_000n, 'agreeing'), 24, 13, 'Agreed on only 13 of its last 24 checkpoints. It is often offline or behind.'));
  // Its room is what 20 times its own stake leaves beside the 48,000 behind it,
  // within what one validator may weigh: from 14,000 of its own, more only takes room.
  const behind = 48_000n * unit, weight = 294_000n * unit, mineNow = 12_000n * unit;
  const roomFor = (own: bigint) => { const vote = weight - own - behind, times = own * 20n - behind; return vote < times ? vote : times; };
  const helps = weight / 21n - mineNow, fits = weight - behind - mineNow;
  if (many) listed.push({ ...make(4, 'Riverbend', 'Two servers, one river.', 12_000n), account: mining });
  if (operator) {
    const v = make(4, 'Riverbend', 'Two servers, one river.', 12_000n);
    const failed = { late: 'current', offline: 'reachable' }[operator as string];
    listed.push({ ...v, account: mining, room: String(roomFor(mineNow)), release: nodes[operator].release, served: 24, agreed: 24,
      operator_reports: { against: 640, reports: 11_020, shares: 11_300, observed_at: 0, out_of_reach: false, miners: 82, miners_against: 5 },
      checks: v.checks.map(c => c.id === failed ? check(false, c.id) : c), stakeable: !failed });
  }
  let page: Page = { name: 'Riverbend', bio: 'Two servers, one river.', website: 'https://riverbend.example', picture: null };
  const dir: Directory = { epoch: 812, open: true, validators: listed,
    newest_release: operator === 'ready' || operator === 'old' || operator === 'offline' ? '1.13.2' : '1.13.3' };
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
    const fresh = joining && wallet() === mining, runs = operator && wallet() === mining;
    const own = runs ? { account: mining, own: '12,000', delegated: '48,000', backers: 28, room: grouped(roomFor(mineNow)), full: false,
      commission: '7', raise: null, chosen: true } : null;
    return {
      open: true, opens_at: null, epoch: 812, agreed: true, address: wallet(), staked: total(mine.behind), coming: total(mine.returning),
      behind: mine.behind.map(b => ({ validator: b.validator, amount: total([b]), plain: plain(BigInt(b.units)), fresh: null })),
      returning: mine.returning.map(r => ({ validator: r.validator, amount: total([r]), hours: r.hours })), validators: own ? [own] : [], own,
      own_stake: fresh ? { validator: mining, amount: '10,000', plain: '10000', fresh: '10,000' }
        : own ? { validator: mining, amount: '12,000', plain: '12000', fresh: null } : null,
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
    async check(order) {
      if (order.action !== 'add' || !operator) return { caution: null, fee: '0.01' };
      const own = nodes[operator], more = toUnits(order.amount ?? '') ?? 0n;
      if (order.amount && own.issue) throw own.issue;
      if (more > fits) throw `Only ${grouped(fits)} ORN fits.`;
      return { fee: '0.01', caution: more > helps ? `Only the first ${grouped(helps)} ORN adds room right now.` : null,
        room: { before: grouped(roomFor(mineNow)), after: grouped(roomFor(mineNow + more)) }, helps: plain(helps), fits: plain(fits), own };
    },
    // The operator's own words about the validator, kept while the preview is open.
    ...operator && {
      async page() { return { verified: true, page }; },
      async save(_: string, next: Page) { page = { ...page, ...next }; return { verified: true, page }; },
      async picture() { throw 'Preview only. Pictures are not kept here.'; },
      async removePicture() { page = { ...page, picture: null }; return { verified: true, page }; },
    },
    async send() { throw 'Preview only. Nothing is staked here.'; },
  };
}
