import type { Display } from '../../preferences.svelte.ts';
import { shown, type Order, type SellOffer } from '../../services/exchange.ts';
import { effective, money, rateOf, type Money, type Rates } from '../../services/market.ts';
import { toUnits } from '../../services/staking.ts';

export const sample = () => import.meta.env.MODE !== 'desktop';

/** What a failed call means for the person: ask for the password, or say it plainly. */
/** What the wallet answers when a newer Orien Wallet is out: swaps need the newest (as in 1.x). */
export const NEEDS_UPDATE = 'The Exchange needs the newest Orien Wallet. Update first: it takes a moment, and the app reopens by itself.';

export function exchangeFailure(error: string, t: Display['t']): { ask: boolean; text: string; update?: boolean } {
  if (error === NEEDS_UPDATE || error.endsWith(NEEDS_UPDATE)) return { ask: false, update: true, text: t(NEEDS_UPDATE) };
  if (error === 'password: needed') return { ask: true, text: t('This wallet has a password. Type it to go on.') };
  if (error === 'password: wrong') return { ask: true, text: t("That is not this wallet's password.") };
  if (error === 'signed-out') return { ask: false, text: t('Sign in to Orien Network under Community to use the exchange.') };
  if (error === 'locked') return { ask: false, text: t('Unlock your wallet to continue.') };
  return { ask: false, text: error };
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

/** Where an order stands, in a line. */
export function stageLine(order: Order, d: Display): string {
  const { t, format } = d;
  const bought = order.ornBought ? Number(toUnits(order.ornBought) ?? 0n) : 0;
  const whole = Number(toUnits(order.orn) ?? 0n);
  if (order.stage === 'cancelled') return t('Stopped');
  if (order.kind === 'offer' && order.stage === 'open' && order.role !== 'buy') return t('Posted · waiting for a buyer. It can be taken while this wallet is open.');
  if (order.kind === 'offer' && order.stageText) return order.stageText;
  if (order.role === 'buy') {
    switch (order.stage) {
      case 'pay':
        if (order.shortBy) return format("Add {0} SOL to this wallet's Solana address", shown(order.shortBy));
        if (order.fromWallet) return t('Paying from your wallet');
        return format('Your turn: send {0} SOL to fund', shown(order.payAmount ?? order.sol));
      case 'opening': case 'registering': return t('Locking on Solana');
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
    default: return t('Locking your ORN');
  }
}

/** A standing sell offer of this wallet's own, as a title. */
export function offerTitle(offer: Pick<SellOffer, 'orn' | 'sol'>, d: Display): string {
  return d.format('Offer {0} ORN for {1} SOL', shown(offer.orn), solShort(offer.sol));
}

