<script lang="ts">
  // The earnings calculator on the 1.x phone app's Staking screen, and your stakes
  // wallet by wallet in its list. The screen reads the open wallet's stake and the
  // list of validators itself and hands them over, and adds the other wallets' totals.
  import { untrack } from 'svelte';
  import Earnings from '../features/staking/Earnings.svelte';
  import { EarningsSession } from '../features/staking/earnings.svelte.ts';
  import Wallets from '../features/staking/Wallets.svelte';
  import { StakingSession } from '../features/staking/session.svelte.ts';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import type { ExplorerRead } from '../services/explorer.ts';
  import type { LinkedWallet, WalletManager } from '../services/management.ts';
  import { isMoney, parseRates, parseTrades, type Money, type Rates, type Trade } from '../services/market.ts';
  import type { Directory, Staking, Stakes } from '../services/staking.ts';
  import type { Snapshot } from '../services/wallet.ts';
  import type { Invoke } from './crew-client.ts';
  import './phone-earnings.css';

  export interface Given {
    address: string; invoke: Invoke; hidden: boolean; money: string; signedIn: boolean;
    wallets: { address: string; name: string }[];
    now?: Staking; dir?: Directory; dirProblem: string;
    /** Where the stakes by wallet go, and who is told what the other wallets have, in units. */
    list: HTMLElement; rest(sums: { staked: bigint; coming: bigint; earned: bigint }, others: boolean): void;
    unstake(wallet: string, validator: string): void;
  }
  let { language, first }: { language: string; first: Given } = $props();
  let given = $state.raw(untrack(() => first));
  /** The screen read its figures again. */
  export function update(next: Given) { given = next; }
  const { address, invoke } = untrack(() => given);
  const display = new Display(untrack(() => ({ language, hidden: first.hidden })));
  setDisplay(display);
  const elsewhere = () => Promise.reject('unavailable');
  const stakes: Stakes = {
    now: elsewhere, validators: elsewhere, check: elsewhere, send: elsewhere,
    positions: addresses => invoke('staking_positions', { addresses }),
  };
  const session = new StakingSession(stakes, () => [], address);
  $effect.pre(() => {
    display.settings.hidden = given.hidden;
    session.now = given.now; session.dir = given.dir; session.dirProblem = given.dirProblem;
  });
  const snapshot = $derived({ overview: { address }, wallets: given.wallets, entries: [],
    walletName: given.wallets.find(w => w.address === address)?.name } as unknown as Snapshot);
  const choices = $derived((given.dir?.validators ?? []).filter(v => v.stakeable && v.account !== address).map(v => v.account));

  const read: ExplorerRead = query => invoke('explorer', {
    path: query.kind === 'checkpoint' ? '/checkpoints/' + query.epoch : '/overview' });
  // Wallets linked to the profile from other devices.
  const manager: Pick<WalletManager, 'list'> = {
    async list() {
      if (!given.signedIn) throw 'signed-out';
      const wallets = await invoke<LinkedWallet[] | null>('board_wallet_states');
      return { account: 0, name: '', wallets: (wallets ?? []).map(w => ({ ...w, address: w.address.toLowerCase() })) };
    },
  };

  const figures = untrack(() => new EarningsSession(stakes, address, read, manager));
  $effect(() => { void given.dir; const now = given.now; untrack(() => void figures.load(snapshot, now)); });
  $effect(() => { const rest = figures.rest(address); if (rest) given.rest(rest, figures.others(address)); });
  // The list is on the screen's other tab.
  function into(node: HTMLElement, target: HTMLElement) {
    target.replaceChildren(node);
    return { destroy: () => node.remove() };
  }
  const picture = (name: string) => invoke<string>('market_image', { name });

  let rates = $state.raw<Rates>({});
  let trades = $state.raw<Trade[]>([]);
  let pricedAt = 0;
  async function prices() {
    if (Date.now() - pricedAt < 119_000) return;
    pricedAt = Date.now();
    try {
      const [book, history] = await Promise.all([
        invoke<{ solana: unknown }>('board_offers'),
        invoke<{ swaps: unknown }>('nexus_request', { request: { kind: 'trades' } }),
      ]);
      rates = parseRates(book.solana); trades = parseTrades(history.swaps);
    } catch { pricedAt = 0; /* the earnings show in ORN alone */ }
  }
  $effect(() => { void given.dir; untrack(() => void prices()); });
  const market = { get money(): Money { return isMoney(given.money) ? given.money : 'usd'; }, get rates() { return rates; }, get trades() { return trades; } };
</script>

<div class="v1-shop phone-earnings">
  <Earnings {session} {figures} {choices} {market} {picture}/>
</div>
<div class="v1-shop phone-earnings phone-stakes" use:into={given.list}>
  <Wallets {session} {figures} current={address} here={given.wallets.map(w => w.address)} {picture} unstake={given.unstake}/>
</div>
