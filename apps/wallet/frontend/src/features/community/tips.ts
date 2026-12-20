import type { ExplorerRead } from '../../services/explorer.ts';
import type { Snapshot } from '../../services/wallet.ts';

// Narrow subset of Send's contracts. A host can include Community without
// providing payments. All arithmetic, approval and signing belong to Send.
interface PaymentState {
  approval: 'device' | 'unavailable' | 'preview';
  sequence: string;
  pending?: unknown;
  blocked?: string | null;
  notice?: string | null;
}
interface Review {
  to: string; amount: string; fee: string; sequence: string; balance: string; resume: null;
}
interface Receipt { to: string; amount: string; fee: string; reference: string; warning?: string | null }
interface Payments {
  quote(amount: string, balance: string | null): Promise<{
    amount: string | null; fee: string | null; total: string | null; problem: string | null;
  }>;
  submit(owner: string, review: Review): Promise<Receipt>;
}

export function tipWallet(controls: { payments?: Payments; explore?: ExplorerRead } | undefined,
  snapshot: Snapshot & { payment?: PaymentState }) {
  if (!controls?.payments || !snapshot.payment) return;
  return {
    payments: controls.payments, explore: controls.explore, state: snapshot.payment, owner: snapshot.overview.address,
    name: ((snapshot.wallets?.find(w => w.address === snapshot.overview.address)?.icon ?? "") + " " + (snapshot.walletName ?? "")).trim(), balance: snapshot.overview.balance,
  };
}
export type Tip = () => ReturnType<typeof tipWallet>;
type Wallet = NonNullable<ReturnType<Tip>>;
export type TipReview = { owner: string; review: Review; total: string };

export function unavailable(wallet: Wallet, to: string) {
  if (wallet.state.blocked) return wallet.state.blocked;
  if (wallet.state.pending) return 'Finish your pending payment in Send before tipping.';
  if (wallet.state.approval === 'unavailable' || wallet.state.approval === 'preview') return 'Sending ORN isn’t available in this build.';
  if (!wallet.balance) return 'Wallet balance unavailable. Refresh before tipping.';
  if (!/^[a-f0-9]{64}$/.test(to) || wallet.owner === to) return 'This address can’t receive your tip.';
}

export async function reviewTip(wallet: Wallet, to: string, value: string): Promise<TipReview> {
  const blocked = unavailable(wallet, to);
  if (blocked || !wallet.balance) throw blocked;
  const { owner, balance, state: { sequence } } = wallet;
  const { amount, fee, total, problem } = await wallet.payments.quote(value, balance);
  if (problem || !amount || !fee || !total) throw problem || 'Fee unavailable. Please try again.';
  return { owner, review: { to, amount, fee, balance, sequence, resume: null }, total };
}

export function current(wallet: Wallet, { owner, review }: TipReview, to: string) {
  return !unavailable(wallet, to) && owner === wallet.owner && review.to === to
    && review.sequence === wallet.state.sequence && review.balance === wallet.balance;
}

export function confirmed({ owner, review }: TipReview, receipt: Receipt) {
  const seq = Number(review.sequence);
  if (receipt.to !== review.to || receipt.amount !== review.amount || receipt.fee !== review.fee
    || !Number.isSafeInteger(seq) || seq < 0 || receipt.reference !== owner + '/' + seq) {
    throw 'Couldn’t match the receipt to this tip. Check Activity before making another payment.';
  }
  return { from: owner, seq };
}
