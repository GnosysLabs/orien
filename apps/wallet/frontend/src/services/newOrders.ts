// Which orders on the Orien Exchange this device hasn't shown yet: what the
// dot beside Exchange in the sidebar stands for, and the yellow bars in the order book.

/**
 * An open order: `key` tells sell offers and buy orders apart, as the market numbers each on its own.
 * `same` is for a sell order whose ORN are locked: a new price gives it another number, and it is
 * known again by whose it is and when it was first placed.
 */
export interface OpenOrder { key: string; same?: string; account: number | null; shown: boolean; /** When it was placed, in seconds. */ created: number }

/** The market's page of both sides, and one minute between reads of it. */
export const ordersPath = 'swaps?coins=sol&sides=sell,buy';
export const ordersEvery = 60_000;
/** Seen orders kept: an order taken off and put back is not new again. */
const KEEP = 1000;

/** The open orders of a market page, or null when it isn't one. */
export function openOrders(page: unknown): OpenOrder[] | null {
  const rows = (page as { offers?: unknown } | null)?.offers;
  if (!Array.isArray(rows)) return null;
  return rows.flatMap((row: Record<string, unknown> | null) => {
    // The part of an offer someone took and gave back isn't an order anyone placed.
    if (!row || !Number.isSafeInteger(row.id) || (row.side !== 'sell' && row.side !== 'buy') || row.parent != null) return [];
    return [{
      key: row.side + row.id,
      ...(row.locked === true && typeof row.seller === 'number' && typeof row.created === 'number' ? { same: `sell${row.seller}@${row.created}` } : {}),
      created: typeof row.created === 'number' ? row.created : 0,
      account: typeof row.seller === 'number' ? row.seller : null,
      // The Exchange leaves out sell offers whose wallet is closed, and buy orders not on the book.
      shown: row.side === 'sell' ? row.seller_online !== false : row.book === true,
    }];
  });
}

/** The keys of the orders the Exchange lists that weren't seen here and aren't this account's own. */
export const newKeys = (orders: OpenOrder[], seen: ReadonlySet<string>, viewer?: number | null): ReadonlySet<string> =>
  new Set(orders.filter(o => o.shown && !seen.has(o.key) && !(o.same && seen.has(o.same)) && (viewer == null || o.account !== viewer)).map(o => o.key));
/** For a first visit, with nothing seen before to go by: the orders placed after `since`, or else the latest one, so the dot always has something to show. */
export function latestKeys(orders: OpenOrder[], since: number, viewer?: number | null): ReadonlySet<string> {
  const others = orders.filter(o => o.shown && (viewer == null || o.account !== viewer));
  const recent = others.filter(o => o.created > since);
  if (recent.length || !others.length) return new Set(recent.map(o => o.key));
  return new Set([others.reduce((a, b) => b.created > a.created ? b : a).key]);
}
export const anyNew = (orders: OpenOrder[], seen: ReadonlySet<string>, viewer?: number | null) => newKeys(orders, seen, viewer).size > 0;

/** The seen orders with these added, the longest unseen dropped first. */
export function remember(seen: ReadonlySet<string>, orders: OpenOrder[]): Set<string> {
  const keys = orders.flatMap(o => o.same ? [o.key, o.same] : [o.key]);
  const now = new Set(keys);
  return new Set([...[...seen].filter(key => !now.has(key)), ...keys].slice(-KEEP));
}
