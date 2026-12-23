import { isFinished, offerSale, orderSale, type Offer, type Order, type SaleStage, type SellOffer } from '../../services/exchange.ts';
import { unitsOf, type Side } from '../../services/market.ts';
import { isHeld } from './held.ts';
import { cardOf, sellCard, type BoardOffer } from './share.ts';

/** One of this wallet's orders as a line of the orders table, in the order book's own terms. */
export interface OrderLine {
  /** Unlike any other line's. */
  id: string;
  side: Side;
  /** SOL for one ORN, as its row in the book has it. */
  price: number;
  /** What is still open of it, as the book counts it. ORN and SOL are whole units. */
  orn: number; sol: number;
  /** ORN filled so far, of all it asked for. */
  filled: number; total: number;
  /** The order, or for a standing offer without one, the offer. */
  order?: Order; offer?: SellOffer;
  /** A sell order with its ORN locked: where it stands. */
  sale?: SaleStage;
  /** Its row in the book, while it has one. */
  row?: string;
  /** The offer as a card to share, while people can trade with it. */
  card?: BoardOffer;
}

/** A row of the book, by its side and number: sell offers and buy orders are numbered apart. */
export const rowKey = (side: Side, id: number) => `${side}-${id}`;

const figures = ({ side, price, orn, sol, filled, total }: BoardOffer) => ({ side, price, orn, sol, filled, total });
const carded = (card: BoardOffer) => ({ ...figures(card), row: rowKey(card.side, card.offer), card });

/** `order` as a line: with the book's own figures while it is there, else what it was made for. */
export function orderLine(order: Order, offers: readonly SellOffer[], buys: readonly Offer[]): OrderLine {
  const card = cardOf(order, offers, buys), stage = orderSale(order, offers), sale = stage ? { sale: stage } : {};
  if (card) return { id: order.id, order, ...sale, ...carded(card) };
  const total = unitsOf(order.orn), sol = unitsOf(order.sol), price = total > 0 ? sol / total : 0;
  const filled = Math.min(total, order.ornBought ? unitsOf(order.ornBought) : 0);
  // Part of it is being traded: the whole order, which its line tells apart (Held.svelte). What is left of it may still be in the book.
  if (isHeld(order)) {
    const listed = buys.some(o => o.mine && o.id === order.serverId);
    return { id: order.id, order, side: order.role, price, orn: total, sol, filled: 0, total, ...(listed ? { row: rowKey('buy', order.serverId!) } : {}) };
  }
  // A finished order says all it was for; one under way, what is left.
  const orn = isFinished(order) || filled >= total ? total : total - filled;
  return { id: order.id, order, ...sale, side: order.role, price, orn, sol: price * orn, filled, total };
}
/** A standing offer that has no order of its own. While its ORN go in or come back it is not in the book, and can't be shared. */
function offerLine(offer: SellOffer): OrderLine {
  const sale = offerSale(offer), card = sellCard(offer);
  return { id: 'own-' + offer.id, offer, ...(sale ? { sale } : {}), ...(sale && sale !== 'open' ? figures(card) : carded(card)) };
}

const waits = (line: OrderLine) => line.sale ? line.sale === 'open' : !!line.offer || line.order?.stage === 'open';
/** An offer without its order was only just placed, or is ending: with the newest. */
const placed = (line: OrderLine) => line.order?.created ?? Number.MAX_SAFE_INTEGER;
const held = (line: OrderLine) => Number(!!line.order && isHeld(line.order));

/**
 * The open orders: those under way first, as they may need something from the person: buy orders
 * being sold to on top, then the newest. Then those waiting on the book as the book lists them: sells above buys, each dearest first.
 */
export function openLines(orders: readonly Order[], own: readonly SellOffer[], offers: readonly SellOffer[], buys: readonly Offer[]): OrderLine[] {
  const lines = orders.filter(o => !isFinished(o)).map(o => orderLine(o, offers, buys));
  // An offer that already has its own order is not listed twice.
  for (const offer of own) if (!orders.some(o => o.offer === offer.id)) lines.push(offerLine(offer));
  const under = lines.filter(line => !waits(line)).sort((a, b) => held(b) - held(a) || placed(b) - placed(a));
  const on = (side: Side) => lines.filter(line => waits(line) && line.side === side).sort((a, b) => b.price - a.price);
  return [...under, ...on('sell'), ...on('buy')];
}

/** SOL in the orders table: figures enough to tell two orders apart. */
export const solText = (sol: number) => String(+(sol >= 1 ? sol.toFixed(4) : sol.toPrecision(4)));

/** Scrolls `list`, and nothing around it, just far enough to show `row` below `top` pixels of headings. */
export function reveal(list: HTMLElement, row: HTMLElement, top = 0) {
  const outer = list.getBoundingClientRect(), inner = row.getBoundingClientRect();
  const above = inner.top - outer.top - top, below = inner.bottom - outer.bottom;
  const by = above < 0 ? above : below > 0 ? Math.min(below, above) : 0;
  if (Math.abs(by) > 1) list.scrollBy({ top: by, behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
}
