import official from '../../services/official.json' with { type: 'json' };
import type { Shop, ShopOrder } from '../../services/community.ts';
import type { Tip } from './tips.ts';

// Paying for shop items in ORN, one ORN for each Ray of the price. The
// Market first takes an order naming the payment about to be made (this
// wallet and the number its next payment will have), then this wallet pays
// the order's ORN to Orien Rays, the wallet that pays Rays cash outs. Send
// does all arithmetic, approval and signing, as for a tip.

type Wallet = NonNullable<ReturnType<Tip>>;
type Review = { to: string; amount: string; fee: string; sequence: string; balance: string; resume: null };
type Receipt = { to: string; amount: string; fee: string; reference: string; warning?: string | null };
export type ShopPayment = { order: ShopOrder; owner: string; review: Review; total: string };

/** The only wallet the shop's ORN may go to, whatever a server says. */
export const RAYS_WALLET = Object.entries(official as Record<string, string>).find(([, name]) => name === 'Orien Rays')?.[0];

const plain = (text: string | null | undefined) => Number((text ?? '').replaceAll(',', ''));

/** Why this wallet can't pay `cost` ORN in the shop now, if it can't. */
export function ornIssue(shop: Shop | undefined, wallet: Wallet | undefined, cost: number): string | undefined {
  if (!shop?.orn?.to) return 'Paying with ORN isn’t open yet. Try again in a few minutes.';
  if (shop.orn.to !== RAYS_WALLET) return 'The shop named a wallet that isn’t Orien Rays, so paying with ORN is off.';
  if (!wallet) return 'Sending ORN isn’t available in this build.';
  const { state } = wallet;
  if (state.blocked) return state.blocked;
  if (state.pending) return 'Finish your pending payment in Send first.';
  // A preview build's sample wallet pays sample ORN.
  if (state.approval !== 'device' && state.approval !== 'preview') return 'Sending ORN isn’t available in this build.';
  if (!shop.orn.wallets.includes(wallet.owner)) {
    return shop.orn.wallets.length ? 'Switch to one of your verified wallets to pay with ORN.' : 'Verify this wallet to pay with ORN.';
  }
  if (!wallet.balance) return 'Wallet balance unavailable. Refresh first.';
  if (plain(wallet.balance) < cost) return 'Not enough ORN in this wallet.';
}

/** The order made, checked, and the payment that pays it with its fee. */
export async function reviewOrder(wallet: Wallet, order: ShopOrder, cost: number): Promise<ShopPayment> {
  const { owner, balance, state: { sequence } } = wallet;
  if (!balance || order.from !== owner || String(order.seq) !== sequence || order.pay_to !== RAYS_WALLET
    || order.status !== 'waiting' || plain(order.orn) !== cost) {
    throw 'Wallet or prices changed. Review again.';
  }
  const { amount, fee, total, problem } = await wallet.payments.quote(order.orn, balance);
  if (problem || !amount || !fee || !total) throw problem || 'Fee unavailable. Please try again.';
  if (plain(amount) !== cost) throw 'Wallet or prices changed. Review again.';
  return { order, owner, review: { to: order.pay_to, amount, fee, balance, sequence, resume: null }, total };
}

/** Whether the reviewed payment still matches this wallet as it is now. */
export function stillCurrent(wallet: Wallet | undefined, { owner, review }: ShopPayment) {
  return !!wallet && owner === wallet.owner && review.sequence === wallet.state.sequence
    && review.balance === wallet.balance && review.to === RAYS_WALLET && !wallet.state.pending && !wallet.state.blocked;
}

/** The receipt is for this payment, with the number the order named. */
export function matches({ owner, review, order }: ShopPayment, receipt: Receipt) {
  return receipt.to === review.to && receipt.amount === review.amount && receipt.fee === review.fee
    && receipt.reference === owner + '/' + order.seq;
}
