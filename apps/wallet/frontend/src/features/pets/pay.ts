import official from '../../services/official.json' with { type: 'json' };
import type { Snapshot, WalletControls } from '../../services/wallet.ts';
import type { PetOrder, PetState } from '../../services/pets.ts';

// Paying for an Orien and its food, with Rays or ORN, as in the Rays shop.
// Rays are taken by the Market at once. For ORN, the Market first takes an
// order naming the payment about to be made (this wallet and the number its
// next payment will have), then this wallet pays the order's ORN to Orien
// Pets. Send does all arithmetic, approval and signing.

type Payments = NonNullable<WalletControls['payments']>;
type Review = { to: string; amount: string; fee: string; sequence: string; balance: string; resume: null };
type Receipt = { to: string; amount: string; fee: string; reference: string; warning?: string | null };
export type PetWallet = { payments: Payments; state: NonNullable<Snapshot['payment']>; owner: string; name: string; balance: string | null };
export type PetPayment = { order: PetOrder; owner: string; review: Review; total: string };

/** The only wallet an Orien's ORN may go to, whatever a server says. Until
 *  Orien Pets is in official.json, nothing can be paid. */
export const PETS_WALLET = Object.entries(official as Record<string, string>).find(([, name]) => name === 'Orien Pets')?.[0];

const plain = (text: string | null | undefined) => Number((text ?? '').replaceAll(',', ''));

export function petWallet({ snapshot, payments }: { snapshot: Snapshot; payments?: Payments }): PetWallet | undefined {
  if (!payments || !snapshot.payment) return;
  const icon = snapshot.wallets?.find(w => w.address === snapshot.overview.address)?.icon ?? '';
  return { payments, state: snapshot.payment, owner: snapshot.overview.address,
    name: (icon + ' ' + (snapshot.walletName ?? '')).trim(), balance: snapshot.overview.balance ?? null };
}

/** What paying with Rays costs for `item`, or nothing where the Market
 *  takes ORN only (one from before Rays could pay for an Orien). */
export function raysCost(state: PetState, item: 'adopt' | 'food', meals: number): number | undefined {
  if (!state.rays || !state.prices.rays) return;
  return item === 'adopt' ? state.prices.rays.adopt : state.prices.packs.find(p => p.meals === meals)?.rays;
}

/** Ready Rays still missing to pay `cost`; 0 when there are enough. */
export const raysShort = (state: PetState, cost: number) => Math.max(0, Math.ceil(cost - (state.rays?.balance ?? 0)));

/** Whether a Ray and an ORN pay the same, so prices can read "10 Rays or ORN". */
export const sameInRays = ({ prices }: PetState) => !!prices.rays
  && plain(prices.adopt) === prices.rays.adopt && plain(prices.meal) === prices.rays.meal;

/** Why this wallet can't pay `cost` ORN for an Orien now, if it can't. */
export function payIssue(state: PetState, wallet: PetWallet | undefined, cost: number): string | undefined {
  if (!state.pay_to || !PETS_WALLET) return 'Adopting isn’t open yet. Try again soon.';
  if (state.pay_to !== PETS_WALLET) return 'Orien Network named a wallet that isn’t Orien Pets, so paying is off.';
  if (!wallet) return 'Sending ORN isn’t available in this build.';
  if (wallet.state.blocked) return wallet.state.blocked;
  if (wallet.state.pending) return 'Finish your pending payment in Send first.';
  if (wallet.state.approval !== 'device' && wallet.state.approval !== 'preview') return 'Sending ORN isn’t available in this build.';
  if (!state.wallets.includes(wallet.owner)) {
    return state.wallets.length ? 'Switch to one of your verified wallets to pay with ORN.' : 'Verify this wallet to pay with ORN.';
  }
  if (!wallet.balance) return 'Wallet balance unavailable. Refresh first.';
  if (plain(wallet.balance) < cost) return 'Not enough ORN in this wallet.';
}

/** The order made, checked, and the payment that pays it with its fee. */
export async function reviewPet(wallet: PetWallet, order: PetOrder, cost: number): Promise<PetPayment> {
  const { owner, balance, state: { sequence } } = wallet;
  if (!balance || order.from !== owner || String(order.seq) !== sequence || order.pay_to !== PETS_WALLET
    || order.status !== 'waiting' || plain(order.orn) !== cost) {
    throw 'Wallet or prices changed. Review again.';
  }
  const { amount, fee, total, problem } = await wallet.payments.quote(order.orn, balance);
  if (problem || !amount || !fee || !total) throw problem || 'Fee unavailable. Please try again.';
  if (plain(amount) !== cost) throw 'Wallet or prices changed. Review again.';
  return { order, owner, review: { to: order.pay_to!, amount, fee, balance, sequence, resume: null }, total };
}

/** Whether the reviewed payment still matches this wallet as it is now. */
export function stillCurrent(wallet: PetWallet | undefined, { owner, review }: PetPayment) {
  return !!wallet && owner === wallet.owner && review.sequence === wallet.state.sequence
    && review.balance === wallet.balance && review.to === PETS_WALLET && !wallet.state.pending && !wallet.state.blocked;
}

/** The receipt is for this payment, with the number the order named. */
export function matches({ owner, review, order }: PetPayment, receipt: Receipt) {
  return receipt.to === review.to && receipt.amount === review.amount && receipt.fee === review.fee
    && receipt.reference === owner + '/' + order.seq;
}
