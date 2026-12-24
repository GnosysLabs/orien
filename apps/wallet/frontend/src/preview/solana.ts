import { isSolanaAddress, type SwapCoin, type SwapQuote, type SwapUnit, type Transfers, type TransferQuote,
  type TransferReceipt } from '../services/payments.ts';
import { networkTabs, type Catalog, type HistoryPage, type PortfolioClient } from '../services/portfolio.ts';
import type { Snapshot } from '../services/wallet.ts';

// Solana for the offline preview: SOL and USDC sends, the Jupiter swap with
// USDC and USDT, and the portfolio client's USDT balance. Every figure is made
// up here; nothing reaches a network.
const solUsd = 148.2;
const decimals: Record<SwapUnit, number> = { SOL: 9, USDC: 6, USDT: 6 };
const wait = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));

function units(text: string, unit: SwapUnit) {
  const [whole, fraction = ''] = text.replaceAll(',', '').split('.');
  return BigInt(whole || '0') * 10n ** BigInt(decimals[unit]) + BigInt(fraction.padEnd(decimals[unit], '0').slice(0, decimals[unit]) || '0');
}
function show(value: bigint, unit: SwapUnit) {
  const scale = 10n ** BigInt(decimals[unit]);
  const fraction = String(value % scale).padStart(decimals[unit], '0').replace(/0+$/, '');
  return String(value / scale) + (fraction ? '.' + fraction : '');
}
const amountOf = (text: string, unit: SwapUnit) => {
  if (!/^(?:\d+(?:\.\d*)?|\.\d+)$/.test(text) || (text.split('.')[1]?.length ?? 0) > decimals[unit] || !/[1-9]/.test(text)) {
    throw 'Enter an amount, such as 12 or 0.25.';
  }
  return units(text, unit);
};

export function sampleSolana(accounts: Snapshot[], selected: () => Snapshot) {
  // USDT isn't one of the wallet's assets: the portfolio client reads it.
  // Savings holds a little USDT and no SOL, as someone new to Solana might.
  const usdt = new Map<string, bigint>(accounts.map((account, index) => {
    const sol = account.otherAssets?.find(asset => asset.unit === 'SOL')?.balance;
    const start = index === 0 && sol !== '0' ? '250' : index === 1 && sol !== null ? '75' : '0';
    return [account.overview.address, units(start, 'USDT')];
  }));
  // The first swap into USDT opens the wallet's USDT account.
  const usdtAccounts = new Set<string>();
  const fee = units('0.000005', 'SOL');
  const deposit = units('0.00203928', 'SOL');

  function account(owner: string) {
    const found = selected();
    if (found.overview.address !== owner) throw 'Wallet changed.';
    if (!found.solanaAddress) throw 'Unlock once to remember this wallet’s public Solana address.';
    return found;
  }
  function held(data: Snapshot, unit: SwapUnit) {
    if (unit === 'USDT') return usdt.get(data.overview.address) ?? 0n;
    return units(data.otherAssets?.find(asset => asset.unit === unit)?.balance ?? '0', unit);
  }
  function set(data: Snapshot, unit: SwapUnit, value: bigint) {
    if (unit === 'USDT') { usdt.set(data.overview.address, value); return; }
    data.otherAssets = data.otherAssets?.map(asset => asset.unit === unit ? { ...asset, balance: show(value, unit) } : asset);
  }

  // ---- Sends ----
  let sendId = 0;
  let send: (TransferQuote & { asset: 'SOL' | 'USDC'; owner: string }) | undefined;
  let sent: TransferReceipt | null = null;
  const transfers: Transfers = {
    async setup(owner) {
      await wait(400);
      const data = selected();
      if (data.overview.address !== owner) throw 'Wallet changed.';
      data.solanaAddress ??= 'sample-sol-' + owner;
    },
    async quote(owner, asset, to, amount) {
      await wait(300);
      const data = account(owner);
      if (!isSolanaAddress(to, true) || to === data.solanaAddress) throw 'Check the recipient’s Solana address.';
      const balance = held(data, asset);
      const sol = held(data, 'SOL');
      const value = amount === null ? (asset === 'SOL' ? balance - fee : balance) : amountOf(amount, asset);
      const total = asset === 'SOL' ? value + fee : value;
      if (value <= 0n || total > balance || sol < fee) throw `Not enough ${asset} for this amount and Solana's fee.`;
      // Solana's own rule: a wallet is left with nothing, or at least this much.
      const least = 329_600n;
      if (asset === 'SOL' && total < balance && balance - total < least)
        throw `This leaves too little SOL in your wallet. Press Max to send it all, or send ${show(balance - fee - least, 'SOL')} SOL or less.`;
      send = { id: ++sendId, owner, asset, recipient: to, amount: show(value, asset), fee: show(fee, 'SOL') + ' SOL',
        total: show(total, asset) + ' ' + asset, after: show(balance - total, asset) + ' ' + asset, account_deposit: null };
      return send;
    },
    async send(owner, id) {
      await wait(700);
      if (!send || send.id !== id || send.owner !== owner) throw 'Review the payment again.';
      const data = account(owner);
      const { asset, recipient, amount } = send;
      send = undefined;
      set(data, asset, held(data, asset) - units(amount, asset) - (asset === 'SOL' ? fee : 0n));
      if (asset !== 'SOL') set(data, 'SOL', held(data, 'SOL') - fee);
      const signature = 'sample-Sig-send' + id;
      data.otherAssets = data.otherAssets?.map(row => row.unit !== asset ? row : { ...row, entries: [
        { direction: 'sent', kind: 'payment', amount, fee: show(fee, 'SOL'), counterparty: recipient, reference: signature,
          time: Math.floor(Date.now() / 1000), note: null, finalized: true }, ...row.entries] });
      sent = { time: Math.floor(Date.now() / 1000), asset, amount, recipient, signature, state: 'finalized' };
      return sent;
    },
    async receipt() { return sent; },
  };

  // ---- The Jupiter swap: SOL against USDC or USDT ----
  let swapId = 0;
  let quoted: { id: number; owner: string; asset: SwapUnit; to: SwapUnit; pay: bigint; receive: bigint; deposit: bigint; gasless: boolean } | undefined;
  let swapped: TransferReceipt | null = null;
  const other = (asset: SwapUnit, to?: SwapUnit): SwapUnit => asset === 'SOL' ? (to === 'USDT' ? 'USDT' : 'USDC') : 'SOL';
  transfers.swap = {
    async max(owner, asset, to) {
      await wait(250);
      const data = account(owner);
      const balance = held(data, asset);
      const extra = asset === 'SOL' ? fee * 2n + (other(asset, to) === 'USDT' && !usdtAccounts.has(owner) ? deposit : 0n) : 0n;
      return balance > extra ? show(balance - extra, asset) : '0';
    },
    async quote(owner, asset, amount, to) {
      await wait(450);
      const data = account(owner);
      const target = other(asset, to);
      const pay = amountOf(amount, asset);
      const opening = target === 'USDT' && !usdtAccounts.has(owner) ? deposit : 0n;
      if (asset !== 'SOL' && pay > held(data, asset)) throw `Not enough ${asset} for this swap.`;
      const value = Number(pay) / 10 ** decimals[asset];
      // A wallet without the SOL for Solana's fee swaps gasless: Jupiter pays
      // the fee for swaps of about $10 or more, for about 0.09%.
      const gasless = asset !== 'SOL' && held(data, 'SOL') < 3_044_280n;
      if (gasless && value < 10) throw "Jupiter can't pay Solana's fee for this swap. Add about 0.004 SOL to this wallet, or swap a larger amount.";
      if (!gasless && held(data, 'SOL') < (asset === 'SOL' ? pay : 0n) + fee + opening) throw "Not enough SOL to swap and pay Solana's fees.";
      // About 0.02% to the pools, as Jupiter's quotes showed.
      const out = (asset === 'SOL' ? value * solUsd : value / solUsd) * (gasless ? 0.9989 : 0.9998);
      const receive = BigInt(Math.floor(out * 10 ** decimals[target]));
      quoted = { id: ++swapId, owner, asset, to: target, pay, receive, deposit: opening, gasless };
      const coin: SwapCoin = asset === 'SOL' ? target as SwapCoin : asset as SwapCoin;
      const quote: SwapQuote = {
        id: swapId, pay: show(pay, asset) + ' ' + asset, receive: show(receive, target) + ' ' + target,
        minimum: show(receive * 995n / 1000n, target) + ' ' + target, fee: gasless ? '0 SOL' : show(fee, 'SOL') + ' SOL',
        deposit: show(opening, 'SOL') + ' SOL', token: coin, gasless, jupiter_fee: gasless ? '0.09%' : null,
      };
      return quote;
    },
    async approve(owner, id) {
      await wait(900);
      if (!quoted || quoted.id !== id || quoted.owner !== owner) throw 'Your quote expired. Review the current rate to continue.';
      const data = account(owner);
      const { asset, to, pay, receive, deposit: opening, gasless } = quoted;
      quoted = undefined;
      set(data, asset, held(data, asset) - pay);
      set(data, to, held(data, to) + receive);
      if (!gasless) set(data, 'SOL', held(data, 'SOL') - fee - opening);
      if (to === 'USDT') usdtAccounts.add(owner);
      swapped = { time: Math.floor(Date.now() / 1000), amount: show(pay, asset) + ' ' + asset,
        recipient: 'Jupiter', signature: 'sample4kQ2mV8pXr1cSwap' + id + 'Lb9xZ3fH', state: 'confirmed' };
      return swapped;
    },
    async status() {
      // Confirmed when sent, finalized a few seconds later.
      if (swapped?.state === 'confirmed' && Date.now() / 1000 - (swapped.time ?? 0) > 4) swapped = { ...swapped, state: 'finalized' };
      return swapped;
    },
  };

  // ---- The portfolio client, for USDT ----
  const catalog = (data: Snapshot): Catalog => ({
    orien: data.overview.address,
    networks: networkTabs.map(network => ({ chain: network.id, name: network.label, units: [network.unit] })),
    addresses: data.solanaAddress ? { bitcoin: 'sample-btc-' + data.overview.address, evm: 'sample-evm-' + data.overview.address,
      solana: data.solanaAddress } : null,
    // The preview sends ORN, SOL and USDC only.
    canSend: false,
  });
  const empty: HistoryPage = { entries: [], next: null, incomplete: false, since: null, through: null };
  async function answer(owner: string, query: Parameters<PortfolioClient['request']>[1]): Promise<unknown> {
    await wait(200);
    const data = selected();
    if (data.overview.address !== owner) throw 'Wallet changed.';
    switch (query.kind) {
      case 'catalog': return catalog(data);
      case 'solana_usdt': return show(usdt.get(owner) ?? 0n, 'USDT');
      case 'prices': return { SOL: solUsd, USDC: 1, USDT: 1, BTC: 101_250, ETH: 3_890, BNB: 712, POL: 0.52, AVAX: 38.4 };
      case 'balances': return Object.fromEntries(networkTabs.filter(n => n.id === query.chain).map(n => [n.unit, '0']));
      case 'history': return empty;
      case 'receipt': return null;
      case 'setup': await transfers.setup(owner); return null;
      default: throw 'The sample data doesn’t do that.';
    }
  }
  const portfolio: PortfolioClient = {
    async profiles() { return []; },
    async picture() { throw 'No picture in the sample data.'; },
    request: async (owner, query) => await answer(owner, query) as never,
    verifiedSolana() { /* Sample addresses are already known. */ },
    async refreshSolana() { /* The snapshot carries SOL and USDC. */ },
    async history() { return { swaps: [] }; },
    usdt: async (_owner, query) => {
      if (query.kind === 'receipt') return null as never;
      throw 'The preview doesn’t send USDT.';
    },
  };
  return { transfers, portfolio };
}
