import { orn } from '../../services/explorer.ts';
import { isRecipient, stillCurrent, type Payments, type Receipt, type Review } from '../../services/payments.ts';
import type { Action, Chat, EnvelopeConfig } from '../../services/messages.ts';
import type { Snapshot } from '../../services/wallet.ts';
import { giftTotal, toUnits } from './model.ts';

type Gift = Extract<Action, { kind: 'gift' }>;
export type Order = { gift: Gift; review: Review; total: string; allowance: string; hours: number };

export function canFund(snapshot: Snapshot, to: string) {
  const state = snapshot.payment;
  return typeof to === 'string' && !!state && !state.blocked && !state.pending && !!snapshot.overview.balance &&
    (state.approval === 'device' || state.approval === 'touch' || state.approval === 'preview') &&
    isRecipient(to, state.approval === 'preview') && !/^(00|01|02|03)\1{31}$/.test(to) &&
    to !== snapshot.overview.address;
}

// Only the native payment quote sets the network fee. The payout allowance
// is part of the transfer to the envelope wallet, never part of the gift.
export async function reviewEnvelope(snapshot: Snapshot, payments: Pick<Payments, 'quote'>,
  chat: Chat, config: EnvelopeConfig, amount: string, shares: number): Promise<Order> {
  const { address: from, balance } = snapshot.overview;
  const to = config.address;
  const sequence = snapshot.payment?.sequence;
  const units = toUnits(amount);
  const funding = giftTotal(amount, shares, config);
  if (!sequence || !units || !funding || !canFund(snapshot, to) ||
      !(chat.kind === 'room' || (chat.kind === 'direct' && chat.id > 0 && shares === 1))) throw 'invalid';
  const value = orn(funding);
  const quote = await payments.quote(value, balance);
  if (quote.problem) throw quote.problem;
  if (quote.amount !== value || !quote.fee || !quote.total) throw 'invalid';
  const review = { to, amount: value, fee: quote.fee, balance, sequence, resume: null };
  const gift: Gift = { kind: 'gift', chat, from, seq: sequence, orn: units, shares };
  return { gift, review, total: quote.total, allowance: orn(String(BigInt(funding) - BigInt(units))), hours: config.hours };
}

export function currentEnvelope({ gift, review, hours }: Order, snapshot: Snapshot, config: EnvelopeConfig) {
  const funding = giftTotal(orn(gift.orn).replaceAll(',', ''), gift.shares, config);
  return !!funding && canFund(snapshot, config.address) && stillCurrent(review, snapshot) &&
    config.address === review.to && snapshot.overview.address === gift.from && config.hours === hours &&
    orn(funding) === review.amount;
}

export function matchesReceipt({ gift, review, total }: Order, receipt: Receipt) {
  return receipt.to === review.to && receipt.amount === review.amount && receipt.fee === review.fee &&
    receipt.total === total && receipt.reference === gift.from + '/' + gift.seq;
}
