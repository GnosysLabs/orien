import type { Label } from '../../labels.ts';
import { orderSale, type Order, type SaleStage, type SellOffer } from '../../services/exchange.ts';

// An order on its way to the public order book: placed here, and nobody else can see it yet.

/** What is happening to it: this wallet pays its SOL, SOL or ORN are being locked, or the book is taking it in. */
export type Step = 'paying' | 'locking' | 'locking-orn' | 'listing';
export interface Listing { step: Step; /** It takes longer than an order usually does. */ slow: boolean }

/** An order is on the book within a minute of being placed, as a rule. */
export const usual = 90;
/** How long one that just opened may be missing from the book as last read, before nothing more is said of it. */
export const settles = 60;

const words: Record<Step, Label> = {
  paying: 'Paying from your wallet', locking: 'Locking on Solana', 'locking-orn': 'Locking your ORN', listing: 'Going on the order book',
};
export const listingText = ({ step }: Listing): Label => words[step];
export const listingTime = ({ slow }: Listing): Label => slow ? 'Taking longer than usual' : 'Usually under a minute';

/**
 * Where `order` is on its way to the book, or nothing once it is there, or when it isn't going there by
 * itself: it needs the person, it is being cancelled, or part of it is already being traded.
 * `listed`: the book as last read has it. `opened`: when it was seen to open (seconds), if that was seen.
 */
export function listingOf(order: Order, listed: boolean, opened: number | undefined, now: number, offers: readonly SellOffer[] = []): Listing | undefined {
  if (listed || order.finished || order.needsApproval || order.shortBy) return undefined;
  const at = (step: Step): Listing => ({ step, slow: now > order.created + usual });
  // The Market has it, and the book was read a moment before. Only for so long: one that is hidden
  // there for a reason of its own isn't on its way.
  const opening = (): Listing | undefined => !order.problem && opened !== undefined && now < opened + settles ? { step: 'listing', slow: false } : undefined;
  if (order.kind === 'offer') {
    const sale = orderSale(order, offers);
    return sale === 'locking' ? at('locking-orn') : sale === 'open' ? opening() : undefined;
  }
  if (order.role !== 'buy') return undefined;
  switch (order.stage) {
    case 'pay': return order.fromWallet ? at('paying') : undefined;
    case 'opening': return at('locking');
    case 'registering': return at('listing');
    case 'open': return opening();
    default: return undefined;
  }
}
/** The same for a standing offer of this wallet's own that has no order: only its ORN going in is known. */
export const offerListing = (sale: SaleStage | undefined): Listing | undefined => sale === 'locking' ? { step: 'locking-orn', slow: false } : undefined;

/** Remembers when each order was seen to open, from one read of the orders to the next. */
export class Opened {
  private stages: Map<string, string> | undefined;
  private at = new Map<string, number>();
  /** Takes the orders as just read. Whether one of them is newly open, so the book should have it now. */
  see(orders: readonly Order[], now: number): boolean {
    const before = this.stages;
    this.stages = new Map(orders.map(o => [o.id, o.stage]));
    let any = false;
    for (const order of orders) {
      const was = before?.get(order.id);
      if (order.stage !== 'open') { this.at.delete(order.id); continue; }
      // Back on the book after part of it was traded is no news; nor is one found open that wasn't just placed.
      if (was === 'open' || was === 'settling' || (was === undefined && now > order.created + usual)) continue;
      this.at.set(order.id, now);
      any = true;
    }
    for (const id of this.at.keys()) if (!this.stages.has(id)) this.at.delete(id);
    return any;
  }
  of = (id: string) => this.at.get(id);
}
