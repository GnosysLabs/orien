import type { Display } from '../../preferences.svelte.ts';
import { engineText } from './engine.ts';
import { shown, type Order, type SaleStage, type SellOffer } from '../../services/exchange.ts';
import type { Label } from '../../labels.ts';
import { effective, money, rateOf, type Money, type Rates } from '../../services/market.ts';
import { toUnits } from '../../services/staking.ts';

export const sample = () => import.meta.env.MODE !== 'desktop';

/** What a failed call means for the person: ask for the password, or say it plainly. */
/** What the wallet answers when a newer Orien Wallet is out: swaps need the newest (as in 1.x). */
export const NEEDS_UPDATE = 'The Exchange needs the newest Orien Wallet. Update first: it takes a moment, and the app reopens by itself.';

export function exchangeFailure(error: string, d: Display): { ask: boolean; text: string; update?: boolean } {
  const { t } = d;
  if (error === NEEDS_UPDATE || error.endsWith(NEEDS_UPDATE)) return { ask: false, update: true, text: t(NEEDS_UPDATE) };
  if (error === 'password: needed') return { ask: true, text: t('This wallet has a password. Type it to go on.') };
  if (error === 'password: wrong') return { ask: true, text: t("That is not this wallet's password.") };
  if (error === 'signed-out') return { ask: false, text: t('Sign in to Orien Network under Community to use the exchange.') };
  if (error === 'locked') return { ask: false, text: t('Unlock your wallet to continue.') };
  return { ask: false, text: engineText(error, d) };
}

/** When to look again quickly: the order is moving. */
export const moving = (order: Pick<Order, 'stage'> | undefined) =>
  !!order && !['open', 'done', 'cancelled'].includes(order.stage);

/** SOL in a list: two decimals, more only when it is tiny. */
export function solShort(text: string | null | undefined): string {
  const n = Number(toUnits(text ?? '') ?? 0n) / 1e9;
  if (!(n > 0)) return '0';
  return n >= 0.01 ? n.toFixed(2) : String(Number(n.toPrecision(2)));
}
/** What SOL comes to in the chosen money, as "≈ $12.34", or nothing without a rate. */
export function approx(sol: string | null | undefined, chosen: Money, rates: Rates, locale: string): string {
  const n = Number(toUnits(sol ?? '') ?? 0n) / 1e9;
  const shownIn = effective(chosen, rates);
  const rate = rateOf(rates, shownIn) ?? rates.usd ?? null;
  return n > 0 && rate ? '≈ ' + money(n * rate, shownIn === 'sol' ? 'usd' : shownIn, locale) : '';
}

/** "Buy 420 ORN for 1.30 SOL". */
export function orderTitle(order: Order, d: Display): string {
  return d.format(order.role === 'buy' ? 'Buy {0} ORN for {1} SOL' : 'Sell {0} ORN for {1} SOL', shown(order.orn), solShort(order.sol));
}

/** A sell order with its ORN locked, in a few words. */
export const saleStatus: Record<SaleStage, Label> = { locking: 'Locking…', open: 'Open · ORN locked', returning: 'Coming back…' };
/** What locking means, said where a sell order is placed and on its page. */
export const LOCKS: Label = 'Your ORN are locked until they sell or you cancel. You can close the wallet.';
/** What cancelling one brings, said before the second tap and until the ORN are back. */
export const RETURNS: Label = "Your ORN come back in a moment, or within the hour if the Exchange can't be reached.";

/** A locked sell order's status: where it stands, or what it needs the person for. */
export const saleLine = (stage: SaleStage, order: Order | undefined, d: Display) =>
  order?.needsApproval && order.stageText ? engineText(order.stageText, d) : d.t(saleStatus[stage]);
/** What becomes of its ORN while it is cancelled, or what is wrong with it. */
export function saleNote(order: Order | undefined, d: Display): string {
  if (order?.problem) return engineText(order.problem, d);
  return order?.stage === 'returning' && order.stageText && !order.needsApproval ? engineText(order.stageText, d) : d.t(RETURNS);
}

/** A sell order from before they locked their ORN, off the Exchange because a newer one has those ORN. */
const offBoard = (order: Order) => !!order.stageText?.startsWith('Off the Exchange,');

/** A swap over a sell offer, in a few words for the orders table (the full sentence is on its page). */
function offerShort(order: Order, d: Display): string | null {
  const { t, format } = d;
  if (order.role === 'buy') {
    switch (order.stage) {
      case 'waiting': return order.shortBy ? format("Add {0} SOL to this wallet's Solana address", shown(order.shortBy)) : t('Waiting for the seller');
      case 'pay': return order.shortBy ? format("Add {0} SOL to this wallet's Solana address", shown(order.shortBy)) : t('Paying from your wallet');
      case 'locking': return t('Locking your SOL');
      case 'confirming': return t('Waiting for the seller');
      case 'claim': return t('Claiming your ORN');
      case 'refunding': return t('Sending your SOL back');
      case 'done': return t('Done · ORN in your wallet');
      default: return null;
    }
  }
  switch (order.stage) {
    case 'open': return t(offBoard(order) ? 'Not on the order book right now' : 'On the swap board');
    case 'approve': return t('Approve to finish your swap');
    case 'locking': return t('Locking your ORN');
    case 'reply': case 'paying': return t('Waiting for the buyer');
    case 'claiming': return t('Taking the SOL');
    case 'done': return t('Done · SOL in your Solana balance');
    default: return null;
  }
}

/** Where an order stands: in a few words with `short` (the orders table), else in full. */
export function stageLine(order: Order, d: Display, short = false): string {
  const { t, format } = d;
  if (short && order.kind === 'offer' && order.stage !== 'cancelled') {
    const brief = offerShort(order, d);
    if (brief) return brief;
  }
  const bought = order.ornBought ? Number(toUnits(order.ornBought) ?? 0n) : 0;
  const whole = Number(toUnits(order.orn) ?? 0n);
  if (order.stage === 'cancelled') return order.kind === 'offer' && order.stageText && /^(Cancelled\.|The price changed)/.test(order.stageText) ? engineText(order.stageText, d) : t('Stopped');
  if (order.kind === 'offer' && order.stage === 'open' && offBoard(order)) return engineText(order.stageText, d);
  if (order.kind === 'offer' && order.stage === 'open' && order.role !== 'buy' && !order.needsApproval) return t('Posted · waiting for a buyer. It can be taken while Orien Wallet is running.');
  if (order.kind === 'offer' && order.stageText) return engineText(order.stageText, d);
  if (order.role === 'buy') {
    switch (order.stage) {
      case 'pay':
        if (order.shortBy) return format("Add {0} SOL to this wallet's Solana address", shown(order.shortBy));
        if (order.fromWallet) return t('Paying from your wallet');
        return format('Your turn: send {0} SOL to fund', shown(order.payAmount ?? order.sol));
      case 'opening': return t('Locking on Solana');
      case 'registering': return t('SOL locked · listing on the order book');
      case 'open': return bought > 0 && bought < whole
        ? format('{0} of {1} ORN bought · the rest live on order book', shown(order.ornBought), shown(order.orn))
        : t('Live on order book · settles automatically');
      case 'settling': return t('Filled · settling (~1 min)');
      case 'cancelling': return t('Cancelling · returning SOL');
      case 'done': return t('Done · ORN in your wallet');
      default: return t('Locking on Solana');
    }
  }
  switch (order.stage) {
    case 'reserving': return t('Reserving the order');
    case 'reporting': return order.needsApproval ? t('Approve to finish your swap') : t('Finishing the sale');
    case 'settling': return t('Filled · settling (~1 min)');
    case 'done': return t('Done · SOL in your Solana balance');
    case 'cancelling': return t('Cancelling · returning SOL');
    default: return order.needsApproval ? t('Approve to finish your swap') : t('Locking your ORN');
  }
}

/** A standing sell offer of this wallet's own, as a title. */
export function offerTitle(offer: Pick<SellOffer, 'orn' | 'sol'>, d: Display): string {
  return d.format('Offer {0} ORN for {1} SOL', shown(offer.orn), solShort(offer.sol));
}

