import type { Label } from '../../labels.ts';
import type { HeldPart, Order } from '../../services/exchange.ts';
import { unitsOf } from '../../services/market.ts';

// Part of an order that is being traded: what it waits for, and what happens to the money if the
// other side never does its part. Only what the wallet and the Market know is said: why someone
// else's wallet doesn't send can't be known from here.

/** A label with what fills its {0}, {1}…: ORN, SOL or a time, each written by the page. */
export type Fill = { orn: number } | { sol: string } | { at: number };
export type Line = { label: Label; fills: Fill[] };
const line = (label: Label, ...fills: Fill[]): Line => ({ label, fills });

/** Sending takes about a minute, and waits up to ten as a network hour ends: longer is out of the ordinary. */
const usual = 12 * 60;
/** Where a part stands: just started, taking long, past the time a seller's wallet still sends, stopped, or on its way. */
export type Phase = 'new' | 'slow' | 'late' | 'dropped' | 'sent' | 'arrived';
export function phaseOf(part: HeldPart, now: number): Phase {
  if (part.state === 'sent' || part.state === 'arrived' || part.state === 'dropped') return part.state;
  // Without the Market's word, the ORN may be on its way for all the wallet knows.
  if (now >= part.sendBy && part.state === 'waiting') return 'late';
  return now > part.since + usual ? 'slow' : 'new';
}
const worst: Phase[] = ['dropped', 'late', 'slow', 'new', 'sent', 'arrived'];

/** Whether part of `order` is being sold to this wallet right now, or its SOL is still held for that. */
export const isHeld = (order: Order) => order.role === 'buy' && order.kind !== 'offer' && order.stage === 'settling' && !!order.parts?.length;
/** A sale of this wallet's own into a buy order, from its start until it ends. */
export const isSelling = (order: Order) => order.role === 'sell' && order.kind !== 'offer' && ['reserving', 'locking', 'reporting'].includes(order.stage);

/** A buy order with a part held, in a few words. */
export function heldStatus(order: Order, now: number): Label {
  const phases = order.parts!.map(part => phaseOf(part, now));
  switch (worst.find(phase => phases.includes(phase))) {
    case 'dropped': return "The seller didn't finish";
    case 'late': return "The seller didn't send";
    case 'slow': return 'Waiting for the seller';
    case 'new': return 'Someone is selling to you';
    default: return 'Your ORN is on its way';
  }
}

/** A buy order's ORN, told apart: arrived, held for a sale, and still on the order book. */
export function split(order: Order) {
  const total = unitsOf(order.orn), received = Math.min(total, order.ornBought ? unitsOf(order.ornBought) : 0);
  const waiting = Math.min(total - received, (order.parts ?? []).reduce((sum, part) => sum + unitsOf(part.orn), 0));
  const left = total - received - waiting;
  return { total, received, waiting, listed: left > 1e-8 ? left : 0 };
}

/** When the last held part's SOL is free again, and whether that is now the likely end. */
export function freeAt(order: Order, now: number): { at: number; likely: boolean } {
  const parts = order.parts!;
  return { at: Math.max(...parts.map(p => p.backAt)), likely: parts.some(p => ['late', 'dropped'].includes(phaseOf(p, now))) };
}

/** One held part of a buy order: what is happening first, then why, and what becomes of its SOL. */
export function partLines(part: HeldPart, now: number): Line[] {
  const orn: Fill = { orn: unitsOf(part.orn) }, sol: Fill = { sol: part.sol }, at: Fill = { at: part.backAt };
  const phase = phaseOf(part, now);
  if (phase === 'arrived') return [line('{0} ORN arrived in your wallet. The sale is finishing.', orn)];
  const over = now >= part.backAt;
  const back = over ? line('The time is up, so your {0} SOL is going back into this order now.', sol)
    : line("You don't need to do anything. Your {0} SOL goes back into this order by itself at about {1}.", sol, at);
  const otherwise = over ? back
    : line("You don't need to do anything. If the ORN doesn't come, your {0} SOL goes back into this order by itself at about {1}.", sol, at);
  switch (phase) {
    case 'dropped': return [line("The seller's wallet stopped the sale of {0} ORN before sending it, so it won't go through.", orn), back];
    case 'late': return [
      line("The seller's wallet hasn't sent the {0} ORN it was selling you.", orn),
      line("It may be closed or offline; Orien can't see which. Wallets stop trying about 30 minutes after a sale starts, so this one probably won't go through."),
      back,
    ];
    // Orien may still be proving what became of it, so its SOL is not promised back yet.
    case 'sent': return [line("The seller sent {0} ORN. It's on its way to your wallet, usually within a minute.", orn), ...over ? [] : [otherwise]];
    case 'slow': return part.state === 'waiting'
      ? [line("Someone is selling you {0} ORN, but their wallet hasn't sent it yet.", orn), line('It has to be open and online to send.'), otherwise]
      : [line('The sale of {0} ORN to you is taking longer than usual.', orn), otherwise];
    default: return [line('Someone is selling you {0} ORN.', orn), line('Their wallet sends it by itself, usually in about a minute, sometimes up to 10.'), otherwise];
  }
}

/** Why a buy order with a part held can't be cancelled, and from when it can. */
export function cancelLines(order: Order, now: number): Line[] {
  const { at, likely } = freeAt(order, now);
  if (now >= at) return [];
  return [
    likely ? line('You can cancel this order from about {0}.', { at }) : line('You can cancel this order once the sale ends, by about {0} at the latest.', { at }),
    line('Until then Solana keeps this SOL set aside for the seller, so a buyer can never take the ORN and get the SOL back too.'),
  ];
}

/** The seller's side: this wallet has to do the sending. */
export function saleLines(order: Order, now: number): Line[] {
  const orn: Fill = { orn: unitsOf(order.orn) }, part = order.parts?.[0];
  if (order.stage === 'reporting') return [
    line('Keep Orien Wallet open until the {0} SOL arrives.', { sol: order.sol }),
    line("Your {0} ORN is locked for the buyer. The SOL usually comes within a minute. If the sale can't finish, your ORN comes back by itself, within about 3 hours.", orn),
  ];
  return [
    ...order.needsApproval ? [line("Your wallet can't send your {0} ORN until you approve this sale.", orn)]
      : [line('Keep Orien Wallet open until the {0} SOL arrives.', { sol: order.sol }),
        line('It sends your {0} ORN by itself, usually in about a minute, sometimes up to 10.', orn)],
    ...part && now < part.sendBy ? [line("If it can't send by about {0}, the sale stops and you keep your ORN.", { at: part.sendBy })] : [],
  ];
}

/** A time of day, never earlier than it is. A sale is over within hours, so it needs no date. */
export const clock = (at: number, language: string) =>
  new Date(Math.ceil(at / 60) * 60_000).toLocaleTimeString(language, { hour: 'numeric', minute: '2-digit' });
