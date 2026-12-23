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
  /** A sell offer that locked no ORN can only be taken while its seller's wallet is open. */ online: boolean;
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
/** The offer a card is about, by the number it has now: a new price gives an order a new one. */
export const findOffer = (board: Board, { side, offer }: OfferRef, outcome?: Outcome | null) =>
  board.offers.find(o => o.side === side && o.offer === (outcome?.now ?? offer));

/** This wallet's own sell offer, as its card shows it. */
export const sellCard = (o: SellOffer): BoardOffer => {
  const orn = unitsOf(o.orn), sol = unitsOf(o.sol);
  return { side: 'sell', offer: o.id, orn, sol, price: orn ? sol / orn : 0, maker: 0, name: o.seller || null, online: !!o.locked || !o.offline, filled: 0, total: orn };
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
    const found = order.role === 'sell' ? offers.find(o => o.mine && o.id === order.offer && (o.stage ?? 'open') === 'open') : undefined;
    return found && sellCard(found);
  }
  const found = order.role === 'buy' && order.serverId ? buys.find(o => o.mine && o.id === order.serverId) : undefined;
  return found && buyCard(found);
}

/**
 * What the Market says became of an order. It names nobody, like the public trade history.
 * `trading`: nothing of it is left to take, and a trade isn't finished yet. `refunded`: a trade
 * fell through and both sides got their coins back. `joined`: merged into another order.
 */
export type OutcomeState = 'open' | 'trading' | 'filled' | 'withdrawn' | 'expired' | 'refunded' | 'joined';
export type Outcome = OfferRef & { state: OutcomeState;
  /** All the order was for. */ orn: number; sol: number;
  /** How much of it really traded, finished trades only. */ filled: number; filledSol: number;
  /** What those trades were worth in dollars then, when known. */ usd: number | null;
  /** When the last of them finished, in seconds. */ at: number | null;
  /** The number it has now, once its price was changed. */ now?: number };
const states: readonly string[] = ['open', 'trading', 'filled', 'withdrawn', 'expired', 'refunded', 'joined'] satisfies OutcomeState[];
/** Whether an order can still change: one that ended never does. */
export const ended = (outcome?: Outcome | null) => !!outcome && outcome.state !== 'open' && outcome.state !== 'trading';

const nameOf = ({ side, offer }: OfferRef) => side + '-' + offer;
/** How many orders one question is about: the app sends the Market no path over 300 letters. */
const asked = 14;
export const outcomesPath = (refs: readonly OfferRef[]) => 'swaps/history/orders?of=' + refs.map(nameOf).join(',');
/** What became of the orders asked about, or nothing when the answer isn't that. */
export function parseOutcomes(page: unknown): Outcome[] | undefined {
  const { orders } = (page ?? {}) as { orders?: unknown };
  if (!Array.isArray(orders)) return;
  const number = (value: unknown) => typeof value === 'number' && Number.isFinite(value) && value > 0 ? value : 0;
  return (orders as Record<string, unknown>[]).flatMap(o => {
    if (!o || (o.side !== 'sell' && o.side !== 'buy') || typeof o.id !== 'number' || !states.includes(o.state as string) || !number(o.orn) || !number(o.lamports)) return [];
    return [{ side: o.side, offer: o.id, state: o.state as OutcomeState, orn: number(o.orn) / 1e9, sol: number(o.lamports) / 1e9,
      filled: number(o.filled) / 1e9, filledSol: number(o.filled_lamports) / 1e9, usd: number(o.usd) || null, at: number(o.at) || null,
      ...(Number.isSafeInteger(o.replaced_by) ? { now: o.replaced_by as number } : {}) }];
  });
}

// Every card on screen shares one read of the list, and of what became of its own orders, again
// each half minute while any is in view.
export type ReadBoard = (path: string) => Promise<unknown>;
/** What a card is told: the open offers, `undefined` when they can't be read just now; and what
 *  became of its order, `null` when the Market can't say, `undefined` when it wasn't asked yet. */
type Update = (board: Board | undefined, outcome: Outcome | null | undefined) => void;
type Reader = { read: ReadBoard; shared: OfferRef; update: Update };
const readers = new Set<Reader>();
const outcomes = new Map<string, Outcome | null>();
let kept: { at: number; board: Board } | undefined;
let timer: ReturnType<typeof setTimeout> | undefined;
let reading: Promise<void> | undefined;

/** Asks about the orders on screen that can still change, or only those not asked about yet. */
async function readOutcomes(onlyNew = false) {
  const read = readers.values().next().value?.read;
  const wanted = new Map([...readers].map(({ shared }) => [nameOf(shared), shared]));
  const refs = [...wanted].filter(([name]) => onlyNew ? !outcomes.has(name) : !ended(outcomes.get(name))).map(([, shared]) => shared);
  if (!read) return;
  await Promise.all(Array.from({ length: Math.ceil(refs.length / asked) }, async (_, at) => {
    const some = refs.slice(at * asked, (at + 1) * asked);
    let found: Outcome[] | undefined;
    try { found = parseOutcomes(await read(outcomesPath(some))); } catch { /* An older Market, or none just now. */ }
    for (const ref of some) {
      const outcome = found && findOutcome(found, ref);
      // What was known stays when it can't be read again.
      if (outcome || !outcomes.has(nameOf(ref))) outcomes.set(nameOf(ref), outcome ?? null);
    }
  }));
}
const findOutcome = (found: Outcome[], { side, offer }: OfferRef) => found.find(o => o.side === side && o.offer === offer);
const tell = (board: Board | undefined) => { for (const { shared, update } of readers) update(board, outcomes.get(nameOf(shared))); };

/** Reads the list now. Resolves once every card has it, or has been told it can't be read. */
export function refreshBoard(): Promise<void> {
  return reading ??= (async () => {
    clearTimeout(timer);
    const first = readers.values().next().value;
    let board: Board | undefined;
    await Promise.all([readOutcomes(), (async () => {
      try { board = first && parseBoard(await first.read(boardPath)); } catch { /* Told below. */ }
    })()]);
    if (board) kept = { at: Date.now(), board };
    tell(board);
    reading = undefined;
    if (readers.size) timer = setTimeout(refreshBoard, 30_000);
    // Cards that came on screen meanwhile.
    askNew();
  })();
}
let asking = false;
/** Asks about orders whose cards just came on screen, all of them at once. */
function askNew() {
  if (asking || reading || ![...readers].some(({ shared }) => !outcomes.has(nameOf(shared)))) return;
  asking = true;
  setTimeout(async () => {
    if (!reading) {
      await readOutcomes(true);
      if (kept) tell(kept.board);
    }
    asking = false;
    askNew();
  }, 0);
}
/** Keeps a card told of the open offers and of what became of its own. */
export function watchBoard(read: ReadBoard, shared: OfferRef, update: Update) {
  const reader = { read, shared, update };
  readers.add(reader);
  const fresh = kept && Date.now() - kept.at < 30_000;
  if (fresh) update(kept!.board, outcomes.get(nameOf(shared)));
  if (readers.size === 1) {
    clearTimeout(timer);
    timer = setTimeout(refreshBoard, fresh ? 30_000 - (Date.now() - kept!.at) : 0);
  }
  if (fresh) askNew();
  return () => {
    readers.delete(reader);
    if (!readers.size) clearTimeout(timer);
  };
}
