import { sampleApps } from './apps.ts';
import { sampleCommunity } from './community.ts';
import { sampleMessenger } from './messages.ts';
import { sampleNode, sampleStakes } from './staking.ts';
import { sampleExchange } from './exchange.ts';
import { sampleMiner } from './miner.ts';
import { sampleExplorer } from './explorer.ts';
import { samplePayments } from './payments.ts';
import { sampleSolana } from './solana.ts';
import { sampleManager, sampleSettings } from './settings.ts';
import type { ActivityEntry, Snapshot, WalletSource } from '../services/wallet.ts';

export const scenarios = ['Sample data', 'Incoming payment', 'Pending payment', 'Interrupted send',
  'Empty wallet', 'Catching up', 'Validators offline', 'Offline', 'Opening'] as const;
export type Scenario = (typeof scenarios)[number];

// Deliberately non-address identifiers. The same snapshot types feed the
// native view. There is no filesystem, network or native access in this source.
export function sampleSnapshot(scenario: Scenario, now = new Date()): Snapshot {
  const empty = scenario === 'Empty wallet';
  const offline = scenario === 'Validators offline';
  // Opening: the saved copy, shown while the first network read is on its way.
  const opening = scenario === 'Opening';
  const waiting = scenario === 'Catching up' || offline || opening;
  const incoming = scenario === 'Incoming payment';
  const entries: ActivityEntry[] = [];
  function add(minutesAgo: number, amount: string, fields: Partial<ActivityEntry>) {
    entries.push({
      direction: 'received', confirmed: true, fee: null, note: null, kind: null, counterparty: null,
      time: Math.floor(now.getTime() / 1000) - minutesAgo * 60, amount, ...fields,
    });
  }
  if (!empty) {
    if (incoming) add(0, '50', { kind: 'payment', counterparty: 'sample-orn-mira-39fa7322' });
    add(4, '125', { kind: 'payment', counterparty: 'sample-orn-alex-65a31c42' });
    add(19, '0.83421904', { kind: 'mining' });
    add(48, '32.5', { direction: 'sent', fee: '0.0325', total: '32.5325', counterparty: 'sample-orn-jules-84be2cfe3bc7a1f', reference: 'sample-main-only/128' });
    add(79, '1.48483', { kind: 'fees', counterparty: 'sample-orn-northstar-e74a1ba8' });
    add(139, '0.821478', { kind: 'mining' });
    add(155, '18.25', { kind: 'payment', counterparty: 'sample-orn-river-847b34ab' });
    add(1470, '12.75', { direction: 'sent', fee: '0.01275', total: '12.76275', counterparty: 'sample-orn-mira-39fa7322' });
    add(1530, '0.09786', { kind: 'fees' });
    add(1650, '2,500', { direction: 'sent', note: 'staked', fee: '0.000001', total: '2,500.000001', counterparty: 'sample-orn-northstar-e74a1ba8' });
    add(1690, '120', { kind: 'claim', counterparty: 'sample-orn-agent-dd1e4ba1', reference: 'sample-orn-agent-dd1e4ba1/0' });
    add(1700, '40.5', { direction: 'sent', note: 'sold', fee: '0.0405', total: '40.5405', counterparty: 'sample-orn-buyer-5b0c77e2', reference: 'sample-main-only/126' });
    add(1755, '500.499999', { kind: 'refund', counterparty: 'sample-orn-agent-37bc39c9', reference: 'sample-main-only/125' });
    for (const [i, agent] of ['ed32b726', 'e2f0ecf4', '37bc39c9'].entries()) add(1760, '500.5', { direction: 'sent', note: 'sell',
      fee: '0.000001', total: '500.500001', counterparty: 'sample-orn-agent-' + agent, reference: 'sample-main-only/' + (123 + i) });
    add(3010, '40', { kind: 'unstaked' });
    add(3130, '40', { direction: 'sent', note: 'unstake', fee: '0.000001', counterparty: 'sample-orn-northstar-e74a1ba8' });
  }
  return {
    walletName: 'Main wallet',
    contacts: {
      'sample-orn-mira-39fa7322': 'Mira Lin',
      'sample-orn-alex-65a31c42': 'Alex Morgan',
      'sample-orn-jules-84be2cfe3bc7a1f': 'Jules Park',
      'sample-orn-northstar-e74a1ba8': 'Northstar',
      'sample-orn-river-847b34ab': 'River Chen',
      'sample-sol-alex-3890453a': 'Alex Morgan',
    },
    hashrate: empty || waiting ? undefined : '8.42 kH/s',
    otherAssets: [
      {
        unit: 'SOL', balance: empty ? '0' : '8.4621',
        entries: empty ? [] : [
          { direction: 'received', time: Math.floor(now.getTime() / 1000) - 4260, kind: 'payment',
            counterparty: 'sample-sol-alex-3890453a', reference: 'sample-Sig-A91kXZ7h', amount: '0.4621', fee: null, note: null, confirmed: true },
        ],
      },
      {
        unit: 'USDC', balance: empty ? '0' : '620',
        entries: empty ? [] : [
          { direction: 'received', time: Math.floor(now.getTime() / 1000) - 90000, kind: 'payment',
            counterparty: null, reference: 'sample-Sig-Cq8KH21a', amount: '120', fee: null, note: null, finalized: true },
        ],
      },
    ],
    overview: {
      address: 'sample-only',
      balance: waiting ? null : empty ? '0' : incoming ? '12,534.567891234' : '12,484.567891234',
      staked: waiting || empty ? null : '2,500',
      answered: offline ? 0 : waiting ? 3 : 16, validators: 16, quorum: !waiting, epoch: 4_218, offline,
    },
    loading: opening || undefined,
    entries,
  };
}

export function sampleSource(scenario: Scenario, photos: string[] = []): WalletSource {
  // Deliberately invalid destinations, even in a QR code or on the clipboard.
  const wallets = [
    { address: 'sample-main-only', name: 'Main wallet' },
    { address: 'sample-savings-only', name: 'Savings', icon: '🌙' },
    { address: 'sample-mining-only', name: 'Mining' },
  ];
  let active = wallets[0]!;
  let notify: (() => void) | undefined;
  const stakes = typeof location === 'undefined' ? null : new URLSearchParams(location.search).get('stakes');
  const balances = scenario === 'Validators offline' ? [] : [sampleSnapshot(scenario).overview.balance, '3,250', sampleNode(stakes) ? '2,410.5' : '41.005'];
  const accounts = wallets.map((wallet, index) => {
    const data = sampleSnapshot(scenario);
    return {
      ...data, wallets, walletName: wallet.name,
      solanaAddress: index === 2 ? null : 'sample-sol-' + wallet.address,
      overview: { ...data.overview, address: wallet.address, balance: balances[index] ?? null,
        staked: index === 0 ? data.overview.staked : null },
      entries: index === 0 ? data.entries : index === 1 ? [] : data.entries.filter(row => row.kind === 'mining'),
      otherAssets: index === 0 ? data.otherAssets : data.otherAssets?.map(asset => ({
        ...asset, balance: index === 1 ? '0' : null, entries: [],
      })),
    };
  });
  const selected = () => accounts[wallets.indexOf(active)]!;
  const solana = sampleSolana(accounts, selected);
  const messages = sampleMessenger();
  const community = sampleCommunity(messages.sharePost, photos,
    scenario === 'Empty wallet' ? 'guest' : scenario === 'Catching up' ? 'unverified' : 'verified');
  // Cards shared into the public room can refer to the feed’s local pictures.
  const chatPicture = messages.picture;
  if (chatPicture) messages.picture = name => chatPicture(name).catch(() => community.picture(name));
  const exchange = sampleExchange(scenario !== 'Validators offline', () => selected().overview.balance,
    typeof location === 'undefined' ? null : new URLSearchParams(location.search).get('placing'));
  return {
    controls: {
      sellable: exchange.sellable,
      miner: sampleMiner(() => active.address, scenario === 'Empty wallet', scenario === 'Catching up' || scenario === 'Validators offline'),
      payments: { ...samplePayments(accounts, selected, scenario === 'Pending payment', scenario === 'Interrupted send'), transfers: solana.transfers },
      portfolio: solana.portfolio,
      explore: sampleExplorer(),
      exchanges: {
        async list() {
          return scenario === 'Validators offline' ? [] : [
            { id: 'xendris', name: 'Xendris', logo: '', about: 'A spot exchange.', pairs: [{ pair: 'ORN/USDT' }] },
            { id: 'harbor', name: 'Harbor Exchange', logo: '', about: 'Spot trading for ORN against stablecoins.', pairs: [{ pair: 'ORN/USDC' }, { pair: 'ORN/USDT' }] },
          ];
        },
        async open() { /* The offline preview never opens external sites. */ },
        orien: exchange,
      },
      messages,
      apps: sampleApps(),
      staking: sampleStakes(() => active.address, sampleNode(stakes), stakes === 'joining', stakes === 'many'),
      settings: sampleSettings(),
      manager: sampleManager(),
      community,
      choose(address) {
        const found = wallets.find(w => w.address === address);
        if (found) { active = found; notify?.(); }
      },
      async balances() {
        return Object.fromEntries(accounts.map(({ overview }) => [overview.address, overview.balance ?? '—']));
      },
    },
    async onSwitch(callback) {
      notify = callback;
      return () => { notify = undefined; };
    },
    async read() {
      if (scenario === 'Offline') throw new Error('Simulated offline');
      return { ...selected() };
    },
  };
}
