import { grouped, plain, toUnits } from './staking.ts';
import type { Label } from '../labels.ts';

// Shapes mirror the exchange_* commands of the native side. Amounts are
// decimal strings; both ORN and SOL are counted to nine decimals.
export interface Offer {
  id: number; seller: string; name: string | null; orn: string; sol: string;
  ornTotal: string; solTotal: string; /** SOL for one ORN. */ price: string;
  orderPubkey: string; expiry: number; mine: boolean;
}
export interface Book {
  open: boolean; signedIn: boolean; solUsd: number | null; maxOrderSol: string; minPartSol: string;
  /** What a take or a buy order needs from the wallet's SOL besides the ORN's price. */
  takeExtraSol?: string | null; orderExtraSol?: string | null;
  /** This wallet's own Solana balance, read with the book. */
  ownSol?: string | null;
  fillerReady: boolean; offers: Offer[];
}
/** A standing sell offer on the book. `price` is SOL for one ORN. */
export interface SellOffer {
  id: number; seller: string; orn: string; sol: string; price: string; mine: boolean; offline: boolean; min: string;
  /** Its ORN are locked on the network until they sell or come back, so its seller's wallet can be closed. */
  locked?: boolean;
  /** Where one of this wallet's own locked offers stands. Only an open one is on the book. */
  stage?: SaleStage | null;
}
/** A locked sell order: its ORN going in, for sale, or on their way back. */
export type SaleStage = 'locking' | 'open' | 'returning';
const isSale = (stage: string): stage is SaleStage => stage === 'locking' || stage === 'open' || stage === 'returning';
/** This wallet's ORN as the Exchange counts them: free, locked in sell orders, and the most one more
 *  sell order can list (what its trades cost in fees is locked on top). */
export interface Sellable { free: string; locked: string; most: string }
/** Where a standing offer of this wallet's own stands, or nothing when it locked no ORN. */
export const offerSale = (offer: SellOffer): SaleStage | undefined => offer.locked ? offer.stage ?? 'open' : undefined;
/** The same for an order: as it says itself, or by its offer on the board. */
export function orderSale(order: Order, offers: readonly SellOffer[]): SaleStage | undefined {
  if (order.kind !== 'offer' || order.role !== 'sell' || isFinished(order)) return undefined;
  // A part being paid for ("paying") is a trade under way.
  if (order.locked) return isSale(order.stage) ? order.stage : undefined;
  const offer = offers.find(o => o.mine && o.id === order.offer);
  return offer && offerSale(offer);
}
/** The Exchange's sell offers: a locked one sells whether or not its seller's wallet is open. */
export const parseOffers = (list: unknown): SellOffer[] =>
  Array.isArray(list) ? (list as SellOffer[]).map(o => o.locked ? { ...o, offline: false } : o) : [];
/** One offer taken, and what the buyer pays and where. */
/** `payAmount` is what to send: a little above `sol`; the surplus comes back. */
export interface Taken { id: string; payAddress: string; payLink: string; sol: string; payAmount: string; orn: string;
  /** The wallet paid it from its own Solana balance. */ paidFromWallet?: boolean; /** SOL the wallet's Solana balance is short by. */ shortBy?: string | null }
export interface BuyPart { offer: number; orn: string; sol: string; seller: string }
export interface BuyPlan { parts: BuyPart[]; orn: string; sol: string; capped: boolean; why?: 'small' | 'parts' | 'limit' | 'book' | null; fitted?: boolean }

/** Why a market buy gets less than asked for, in words (English, to translate). */
export function cappedReason(why: BuyPlan['why']): Label {
  switch (why) {
    case 'small': return 'The rest is under 0.01 SOL, the smallest buy from one offer.';
    case 'parts': return 'One buy takes at most 5 offers. Buy again for the rest.';
    case 'limit': return 'The other sell offers are above your price limit.';
    case 'book': return "That's all the sell offers have right now.";
    default: return 'Only part of this can be bought right now.';
  }
}

export type Stage = 'pay' | 'opening' | 'registering' | 'open' | 'settling' | 'cancelling' | 'done'
  | 'cancelled' | 'reserving' | 'locking' | 'reporting' | (string & {});
export interface Order {
  id: string; role: 'buy' | 'sell'; stage: Stage; orn: string; sol: string; ornBought: string | null;
  payAddress: string | null; payAmount: string | null; payLink: string | null; arrived: string | null;
  refund: string | null; payout: string | null; expiry: number | null; created: number;
  cancelledWhy: string | null; problem: string | null; needsApproval: boolean; canCancel: boolean;
  finished: boolean; other: string | null; sentSig: string | null;
  /** 'offer' for a swap over a standing sell offer. */
  kind?: 'book' | 'offer' | null;
  /** The swap board's number for the offer. */
  offer?: number | null;
  /** The Market's number for a buy order, once it is on the order book. */
  serverId?: number | null;
  /** An open offer whose wallet is not open, so nobody can take it. */
  offline?: boolean;
  /** A sell order whose ORN are locked on the network: `stage` is a SaleStage, or "paying" and
   *  "done" for what someone buys of it. */
  locked?: boolean;
  /** The engine's own words for where a swap stands, when it has them. */
  stageText?: string | null;
  /** The wallet pays this take from its own Solana balance. */
  fromWallet?: boolean;
  /** SOL to add to this wallet's Solana address for it to pay. */
  shortBy?: string | null;
  /** The parts of a buy order being sold to this wallet, or the one part a sale is for. */
  parts?: HeldPart[];
}
/** Part of a buy order while someone sells into it: its SOL is held for that seller. */
export interface HeldPart {
  orn: string; sol: string;
  /** When it started, as far as is known; when a seller's wallet stops trying to send; when the SOL is free again. */
  since: number; sendBy: number; backAt: number;
  /** The seller's ORN: not sent, sent, here, or never coming as the seller stopped. Null when the Market doesn't say. */
  state: 'waiting' | 'sent' | 'arrived' | 'dropped' | null;
}
export interface Mine { signedIn: boolean; orders: Order[]; recovered?: { sol: string; to: string } | null; problem?: string | null }

export interface OrienExchange {
  book(): Promise<Book>;
  mine(): Promise<Mine>;
  /** `request` names this one order: asked again with it, the wallet answers with
   *  the order it already placed instead of placing another. */
  buy(orn: string, sol: string, refund: string, password: string | null, request?: string): Promise<{ id: string }>;
  /** `batch` names the market order a part belongs to: its parts share one approval. */
  sell(serverId: number, orn: string, payout: string, password: string | null, batch?: string): Promise<{ id: string }>;
  cancel(id: string): Promise<void>;
  finish(id: string, password: string | null): Promise<Order>;
  offers(): Promise<SellOffer[]>;
  sellable(): Promise<Sellable>;
  /** Locks the ORN on the network, which can take a few seconds, and puts them up for sale. */
  postOffer(orn: string, sol: string, payout: string, password: string | null): Promise<void>;
  /** Buys `orn` of an offer for at most `sol`, the price the person was shown for them. */
  takeOffer(offer: number, orn: string, sol: string, refund: string, password: string | null, batch?: string): Promise<Taken>;
  cancelOffer(offer: number, password: string | null): Promise<void>;
  finishOffer(id: string, password: string | null): Promise<void>;
  /** `offer` keeps the plan to that one sell offer. */
  planBuy(by: 'orn' | 'sol', amount: string, limit?: string, offer?: number): Promise<BuyPlan>;
  /** Installs the newest Orien Wallet; the app reopens by itself. */
  update(): Promise<void>;
  /** A read-only page of the market: `swaps?coins=sol&sides=sell`, `swaps/history` (with `mine=1`, only one's own), `swaps/mine`, `swaps/goal`, `books/mine`. */
  market(path: string): Promise<unknown>;
  /** Claims this account's Rays for today's trades goal; answers as `swaps/goal` does (services/goal.ts). */
  claimGoal(): Promise<unknown>;
}

const UNIT = 1_000_000_000n;
/** Anything a Solana address can be: base58, 32 to 44 characters. */
export const validAddress = (text: string, sample = false) =>
  /^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test(text.trim()) || (sample && /^sample-[\w-]+$/.test(text.trim()));

/** Money typed by a person, or null when it is not a positive amount. */
export function amount(text: string): bigint | null {
  const value = toUnits(text.trim());
  return value !== null && value > 0n ? value : null;
}
const ceilDiv = (a: bigint, b: bigint) => (a + b - 1n) / b;

/** SOL for one ORN, as plain text. Null when either side is missing. */
export function pricePerOrn(orn: bigint | null, sol: bigint | null): string | null {
  if (!orn || !sol || orn <= 0n || sol <= 0n) return null;
  return short(sol * UNIT / orn);
}
/** A price in whole units, at most six decimals unless it is tiny. */
export function short(units: bigint): string {
  const text = plain(units);
  const [whole = '0', fraction = ''] = text.split('.');
  if (fraction.length <= 6) return text;
  if (units >= 1_000n * 1_000n) {
    const cut = fraction.slice(0, 6).replace(/0+$/, '');
    return cut ? whole + '.' + cut : whole;
  }
  return text;
}
/** An ORN or SOL amount as shown: grouped thousands, exact decimals. */
export function shown(text: string | null | undefined): string {
  const units = text ? toUnits(text) : null;
  return units === null ? '—' : grouped(units);
}

export type SellProblem = 'amount' | 'more' | 'least' | 'leaves' | 'balance' | 'whole';
export interface SellQuote { orn: bigint; sol: bigint; whole: boolean; problem?: SellProblem; least?: bigint; most?: bigint }

/**
 * Selling `text` ORN into a buy order. Any part works when it is worth at
 * least `minPartSol` and leaves at least that much of the order; otherwise
 * the whole order must be sold. The buyer's SOL for a part is shared out by
 * the order's own price, rounded down.
 */
export function sellQuote(offer: Pick<Offer, 'orn' | 'sol' | 'ornTotal' | 'solTotal'>, text: string,
  minPartSol: string, balance?: string | null): SellQuote {
  const left = toUnits(offer.orn) ?? 0n, leftSol = toUnits(offer.sol) ?? 0n;
  const totalOrn = toUnits(offer.ornTotal) ?? left, totalSol = toUnits(offer.solTotal) ?? leftSol;
  const min = toUnits(minPartSol) ?? 0n;
  const limits = partLimits(left, leftSol, totalOrn, totalSol, min);
  const orn = amount(text);
  if (orn === null) return { orn: 0n, sol: 0n, whole: false, problem: 'amount', ...limits };
  if (orn > left) return { orn, sol: 0n, whole: false, problem: 'more', ...limits };
  const have = balance ? toUnits(balance.replace(/,/g, '')) : null;
  if (orn === left) {
    const quote: SellQuote = { orn, sol: leftSol, whole: true, ...limits };
    if (have !== null && orn > have) quote.problem = 'balance';
    return quote;
  }
  const sol = totalSol * orn / totalOrn;
  const base = { orn, sol, whole: false, ...limits };
  if (limits.most === undefined) return { ...base, problem: 'whole' };
  if (sol < min) return { ...base, problem: 'least' };
  if (leftSol - sol < min) return { ...base, problem: 'leaves' };
  if (have !== null && orn > have) return { ...base, problem: 'balance' };
  return base;
}
/** The smallest and largest part (in ORN units) that can be sold; most is undefined when only all will do. */
export function partLimits(left: bigint, leftSol: bigint, totalOrn: bigint, totalSol: bigint, min: bigint) {
  if (totalSol <= 0n) return {};
  const least = ceilDiv(min * totalOrn, totalSol);
  // Largest part that still leaves `min` SOL behind.
  let most = left - ceilDiv(min * totalOrn, totalSol);
  const kept = (part: bigint) => leftSol - totalSol * part / totalOrn;
  if (most > 0n && kept(most) < min) most -= ceilDiv((min - kept(most)) * totalOrn, totalSol) + 1n;
  if (most < least || most <= 0n) return { least };
  return { least, most };
}

export type BuyProblem = 'amount' | 'price' | 'big' | 'small';
/** What is wrong with a buy order typed in, or null. `sol` is the whole price. */
export function buyProblem(ornText: string, solText: string, maxOrderSol: string, minPartSol: string): BuyProblem | null {
  if (!ornText.trim()) return null;
  if (!amount(ornText)) return 'amount';
  if (!solText.trim()) return null;
  const sol = amount(solText);
  if (!sol) return 'price';
  const most = toUnits(maxOrderSol), least = toUnits(minPartSol);
  if (most !== null && most > 0n && sol > most) return 'big';
  if (least !== null && sol < least) return 'small';
  return null;
}

export type Status = 'waiting' | 'locking' | 'live' | 'filling' | 'closing' | 'done' | 'cancelled'
  | 'reserving' | 'sending' | 'reporting';
export function statusOf(order: Pick<Order, 'role' | 'stage'>): Status {
  const sell = order.role === 'sell';
  switch (order.stage) {
    case 'pay': return 'waiting';
    case 'opening': case 'registering': return 'locking';
    case 'open': return 'live';
    case 'settling': return 'filling';
    case 'cancelling': return 'closing';
    case 'done': return 'done';
    case 'cancelled': return 'cancelled';
    case 'reserving': return 'reserving';
    case 'reporting': return 'reporting';
    default: return sell ? 'sending' : 'locking';
  }
}
export const isFinished = (order: Order) => order.finished || order.stage === 'done' || order.stage === 'cancelled';
/** Buyer orders still waiting for the person's payment. */
export const awaitingPayment = (order: Order) => order.role === 'buy' && order.stage === 'pay';

/** Bought share, 0 to 100. */
export function progress(order: Pick<Order, 'orn' | 'ornBought'>): number {
  const total = toUnits(order.orn), done = order.ornBought ? toUnits(order.ornBought) : 0n;
  if (!total || !done) return 0;
  return Number(done >= total ? 100n : done * 100n / total);
}

/** What a plan buys and costs, or null when it takes nothing. */
export function planSummary(plan: BuyPlan | null | undefined): { orn: number; sol: number; parts: number } | null {
  if (!plan || !plan.parts.length) return null;
  return { orn: Number(toUnits(plan.orn) ?? 0n) / 1e9, sol: Number(toUnits(plan.sol) ?? 0n) / 1e9, parts: plan.parts.length };
}
/** Takes each part one after the other; stops at the first failure and says what was taken. */
/** An error that stops a whole order: a password to ask, or an update to install. */
/** An error that leaves open whether the take went through (its answer was lost). */
const unsure = (error: unknown) => /can't be reached|couldn't reach|timed out|can't read|may still go through|couldn't save this approval/i.test(errorText(error));
/** The offer isn't what the person was shown any more, so nothing of it was bought. */
const changed = (error: unknown) => /price just changed|less of it is left/i.test(errorText(error));
const stopsAll = (error: unknown) => /password: (needed|wrong)|Approval cancelled|signed-out|needs the newest Orien Wallet/i.test(errorText(error));
/**
 * Takes each part, going on past a part that fails (another buyer took that
 * offer first, say), as 1.x did. With `again`, the SOL a failed part left
 * unspent is planned again over the other offers, up to two more rounds,
 * never over an offer that failed or was already taken.
 */
/** Takes `parts` one after another. When some fail (someone else got there
 *  first), `again` is asked, as 1.x, for offers costing what the failed ones
 *  would have (`missedSol`), twice at most. */
export async function takeParts(service: Pick<OrienExchange, 'takeOffer'>, parts: readonly BuyPart[], refund: string, password: string | null = null,
  again?: (skip: ReadonlySet<number>, missedSol: number) => Promise<readonly BuyPart[]>): Promise<{ taken: Taken[]; error?: unknown }> {
  const taken: Taken[] = [];
  const tried = new Set<number>();
  // One approval for the whole order, and only for it.
  const batch = newBatch();
  let error: unknown;
  let failed = false;
  let next = parts;
  for (let round = 0; round < 3 && next.length; round++) {
    failed = false;
    let missed = 0;
    for (const part of next) {
      if (tried.has(part.offer)) continue;
      tried.add(part.offer);
      try { taken.push(await service.takeOffer(part.offer, part.orn, part.sol, refund, password, batch)); }
      catch (e) {
        error = e; failed = true;
        if (stopsAll(e)) return { taken, error };
        // Only an offer the board refused is bought elsewhere: a take whose
        // answer was lost may have gone through, and is paid when found. Nor
        // one whose price changed: the person looks at that first.
        if (!unsure(e) && !changed(e)) missed += Number(toUnits(part.sol) ?? 0n) / 1e9;
      }
    }
    if (!failed || !again || !(missed > 0)) break;
    try { next = await again(tried, missed); } catch { break; }
  }
  return failed ? { taken, error } : { taken };
}
/** A name for one market order, so its parts share one approval. */
export function newBatch(): string {
  const bytes = new Uint8Array(12);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('');
}
/** How long a buy order that wasn't answered for keeps its name. */
export const attemptLife = 10 * 60_000;
/**
 * Places buy orders so that one is never placed twice. A press while the same
 * order is still being placed (from another copy of the form, too) gets that
 * order's answer; a press after a failure names the same order, so if the
 * first went through after all, the wallet gives that one back. Once an order
 * is placed, the next press is a new one. Nothing is tried again by itself.
 */
export class Placing {
  private last: { terms: string; request: string; at: number; going?: Promise<{ id: string }> } | undefined;
  private service: Pick<OrienExchange, 'buy'>;
  private now: () => number;
  constructor(service: Pick<OrienExchange, 'buy'>, now: () => number = Date.now) { this.service = service; this.now = now; }
  buy(orn: string, sol: string, refund: string, password: string | null): Promise<{ id: string }> {
    const terms = orn + '|' + sol;
    let order = this.last;
    if (order?.terms === terms && order.going) return order.going;
    if (order?.terms !== terms || this.now() - order.at > attemptLife) order = { terms, request: newBatch(), at: 0 };
    order.at = this.now();
    this.last = order;
    return order.going = this.place(order, orn, sol, refund, password);
  }
  private async place(order: NonNullable<Placing['last']>, orn: string, sol: string, refund: string, password: string | null) {
    try {
      const made = await this.service.buy(orn, sol, refund, password, order.request);
      if (this.last === order) this.last = undefined;
      return made;
    } finally { order.going = undefined; }
  }
}
/** The dearest price per ORN, in SOL, among `parts`: a re-buy never pays more. */
export function ceilingOf(parts: readonly BuyPart[]): number {
  // Shown amounts carry thousands commas ("1,500"): read as typed money, not Number().
  const units = (text: string) => Number(toUnits(text) ?? 0n);
  return Math.max(0, ...parts.map(p => units(p.sol) / Math.max(units(p.orn), 1)));
}
/** A swap over a standing sell offer. */
export const isOfferSwap = (order: Pick<Order, 'kind'>) => order.kind === 'offer';

export const pollInterval = 20_000;
/** While the Market says signed out, look again this often: signing in happens elsewhere in the app, and the exchange should notice within seconds. */
export const signInRecheck = 3_000;
export const recheckDelay = (signedIn: boolean): number | null => (signedIn ? null : signInRecheck);

/** Runs `run` on a timer, never starting one while the last is still going. */
export class Poller {
  private running = false;
  private timer: ReturnType<typeof setInterval> | undefined;
  private run: () => Promise<unknown>;
  private ms: number;
  private paused: () => boolean;
  constructor(run: () => Promise<unknown>, ms = pollInterval, paused: () => boolean = () => false) {
    this.run = run; this.ms = ms; this.paused = paused;
  }
  /** False when skipped because a run was in flight or the page is hidden. */
  async tick(): Promise<boolean> {
    if (this.running || this.paused()) return false;
    this.running = true;
    try { await this.run(); } catch { /* the caller shows its own problems */ }
    finally { this.running = false; }
    return true;
  }
  start() {
    this.stop();
    void this.tick();
    this.timer = setInterval(() => void this.tick(), this.ms);
  }
  stop() { if (this.timer) clearInterval(this.timer); this.timer = undefined; }
}

/** A read that never runs twice at once: whoever asks meanwhile gets the one under way. */
export class OneRead {
  private going: Promise<void> | undefined;
  private read: () => Promise<unknown>;
  /** When the last one began, by `Date.now()`. */
  began = 0;
  constructor(read: () => Promise<unknown>) { this.read = read; }
  run(): Promise<void> {
    if (this.going) return this.going;
    this.began = Date.now();
    const going = this.read().then(() => {}, () => { /* the read keeps what went wrong */ }).finally(() => { this.going = undefined; });
    return this.going = going;
  }
  private next: Promise<void> | undefined;
  /** One that begins from now on: after the one under way, whose answer may be from before. */
  fresh(): Promise<void> {
    if (!this.going) return this.run();
    return this.next ??= this.going.then(() => { this.next = undefined; return this.run(); });
  }
}

export function errorText(error: unknown): string {
  return typeof error === 'string' ? error : error instanceof Error ? error.message : 'Something went wrong.';
}

/** The order a page follows, through every stage: a taken or posted offer is
 *  listed as "offer-N" until its swap starts, then under the swap's own id. */
export function findOrder(orders: Order[], id: string | undefined): Order | undefined {
  if (!id) return undefined;
  const exact = orders.find(o => o.id === id);
  if (exact) return exact;
  const board = /^offer-(\d+)$/.exec(id)?.[1];
  if (board) return orders.find(o => o.kind === 'offer' && o.offer === Number(board));
  return undefined;
}
