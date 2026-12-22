import type { Row, Side } from '../../services/market.ts';
import { offerPrice, unitsOf } from '../../services/market.ts';
import type { Offer, Order, SellOffer } from '../../services/exchange.ts';
import { ordersPath } from '../../services/newOrders.ts';

// An Exchange offer shared in a chat or Community: a link on the last line, drawn as a card. The
// card shows what the Market says about the offer now. Nothing it shows or trades comes from the
// message, which anyone can type.

/** Which offer: sell offers and buy orders are numbered apart. */
export type OfferRef = { side: Side; offer: number };
export type SharedOffer = OfferRef & { url: string; caption: string;
  /** The message also says the offer in words, for apps that can't draw the card. */ line: boolean };

const link = /(?:^|\n)(https:\/\/orien\.network\/community\/\?offer=(sell|buy)-([1-9]\d{0,11}))$/;
const words = /(?:^|\n)(?:Selling|Buying) [\d,.]+ ORN for [\d,.]+ SOL on the Orien Exchange$/;
export const offerLink = ({ side, offer }: OfferRef) => `https://orien.network/community/?offer=${side}-${offer}`;

/** What apps from before the card show with the link, in English like the rest of what they don't know. */
export function offerLine(side: Side, orn: number, sol: number) {
  const plain = (n: number, digits: number) => n.toLocaleString('en-US', { maximumFractionDigits: digits });
  return `${side === 'sell' ? 'Selling' : 'Buying'} ${plain(orn, 4)} ORN for ${plain(sol, 9)} SOL on the Orien Exchange`;
}

/** The offer a post or message shares: only an exact link on its last line counts. */
export function sharedOffer(body?: string | null): SharedOffer | undefined {
  const match = link.exec(body ?? '');
  if (!body || !match) return;
  const said = body.slice(0, match.index).trimEnd();
  const line = words.exec(said);
  return { side: match[2] as Side, offer: Number(match[3]), url: match[1]!, line: !!line,
    caption: line ? said.slice(0, line.index).trimEnd() : said };
}

/** An open offer as the Market lists it. ORN and SOL are what is still left of it. */
export type BoardOffer = OfferRef & {
  orn: number; sol: number; /** SOL for one ORN. */ price: number;
  /** The maker's account number and name. */ maker: number; name: string | null;
  /** A sell offer can only be taken while its seller's wallet is open. */ online: boolean;
  /** How much of a buy order is filled, in ORN, and all it asked for. */ filled: number; total: number;
};
export type Board = { offers: BoardOffer[]; /** SOL's price in each currency, as services/market.ts reads it. */ solana: unknown };
/** The Market's list of every open SOL offer, both sides. */
export const boardPath = ordersPath;

/** The open offers, or nothing when the answer isn't the Market's list. */
export function parseBoard(page: unknown): Board | undefined {
  const { offers, solana } = (page ?? {}) as { offers?: unknown; solana?: unknown };
  if (!Array.isArray(offers)) return;
  const units = (value: unknown) => typeof value === 'number' && Number.isFinite(value) && value > 0 ? value / 1e9 : 0;
  const list: BoardOffer[] = [];
  for (const o of offers as Record<string, unknown>[]) {
    // Buy orders are the ones locked on the order book: only those can be sold into.
    if (!o || o.coin !== 'sol' || (o.state ?? 'open') !== 'open' || typeof o.id !== 'number' || (o.side === 'buy' && o.book !== true)) continue;
    const orn = units(o.orn), sol = units(o.lamports), total = units(o.orn_total) || orn;
    if (!orn || !sol) continue;
    list.push({ side: o.side === 'buy' ? 'buy' : 'sell', offer: o.id, orn, sol, price: sol / orn, maker: typeof o.seller === 'number' ? o.seller : 0,
      name: typeof o.seller_name === 'string' ? o.seller_name : null, online: o.seller_online !== false, filled: Math.max(0, total - orn), total });
  }
  return { offers: list, solana };
}

/** The Market's list holds this many sell offers: one missing from a full list may still be open. */
export const listed = 200;
export const findOffer = (board: Board, { side, offer }: OfferRef) => board.offers.find(o => o.side === side && o.offer === offer);

/** This wallet's own sell offer, as its card shows it. */
export const sellCard = (o: SellOffer): BoardOffer => {
  const orn = unitsOf(o.orn), sol = unitsOf(o.sol);
  return { side: 'sell', offer: o.id, orn, sol, price: orn ? sol / orn : 0, maker: 0, name: o.seller || null, online: !o.offline, filled: 0, total: orn };
};
const buyCard = (o: Offer): BoardOffer => {
  const orn = unitsOf(o.orn), total = unitsOf(o.ornTotal) || orn;
  return { side: 'buy', offer: o.id, orn, sol: unitsOf(o.sol), price: offerPrice(o), maker: 0, name: o.name, online: true, filled: Math.max(0, total - orn), total };
};
/** Anyone's offer, from its line in the order book. */
export const rowCard = (row: Row, side: Side): BoardOffer => row.offer ? buyCard(row.offer)
  : { side, offer: row.id, orn: row.orn, sol: row.sol, price: row.price, maker: 0, name: row.name, online: !row.offline, filled: 0, total: row.orn };
/** What sharing one of this wallet's orders shows: only an order people can trade with now has a card. */
export function cardOf(order: Order, offers: readonly SellOffer[], buys: readonly Offer[]): BoardOffer | undefined {
  if (order.stage !== 'open') return;
  if (order.kind === 'offer') {
    const found = order.role === 'sell' ? offers.find(o => o.mine && o.id === order.offer) : undefined;
    return found && sellCard(found);
  }
  const found = order.role === 'buy' && order.serverId ? buys.find(o => o.mine && o.id === order.serverId) : undefined;
  return found && buyCard(found);
}

// Every card on screen shares one read of the list, again each half minute while any is in view.
export type ReadBoard = () => Promise<unknown>;
type Reader = { read: ReadBoard; update: (board: Board | undefined) => void };
const readers = new Set<Reader>();
let kept: { at: number; board: Board } | undefined;
let timer: ReturnType<typeof setTimeout> | undefined;
let reading: Promise<void> | undefined;

/** Reads the list now. Resolves once every card has it, or has been told it can't be read. */
export function refreshBoard(): Promise<void> {
  return reading ??= (async () => {
    clearTimeout(timer);
    const first = readers.values().next().value;
    try {
      const board = first && parseBoard(await first.read());
      if (board) kept = { at: Date.now(), board };
      for (const reader of readers) reader.update(board ?? undefined);
    } catch { for (const reader of readers) reader.update(undefined); }
    finally {
      reading = undefined;
      if (readers.size) timer = setTimeout(refreshBoard, 30_000);
    }
  })();
}
/** Keeps a card told of the open offers; `undefined` when they can't be read just now. */
export function watchBoard(read: ReadBoard, update: Reader['update']) {
  const reader = { read, update };
  readers.add(reader);
  const fresh = kept && Date.now() - kept.at < 30_000;
  if (fresh) update(kept!.board);
  if (readers.size === 1) {
    clearTimeout(timer);
    timer = setTimeout(refreshBoard, fresh ? 30_000 - (Date.now() - kept!.at) : 0);
  }
  return () => {
    readers.delete(reader);
    if (!readers.size) clearTimeout(timer);
  };
}
