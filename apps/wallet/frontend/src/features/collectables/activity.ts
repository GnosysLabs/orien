import { priceUnits } from './collections.ts';
import type { CollectableRow } from '../../services/community.ts';

export type Sale = { n: number; at: number; units: string; seller: string | null; buyer: string | null };
type Page = { sales: Sale[]; next: string | null };

// Reuse the open collection's request between the chart and individual pieces.
let recent: { id: string; expires: number; pending: Promise<Sale[]> } | undefined;
export function saleHistory(id: string) {
  if (recent?.id === id && recent.expires > Date.now()) return recent.pending;
  const pending = readHistory(id);
  recent = { id, pending, expires: Date.now() + 20_000 };
  void pending.catch(() => { if (recent?.pending === pending) recent = undefined; });
  return pending;
}

async function readHistory(id: string) {
  if (id !== '1' && !/^c[0-9a-f]{16}$/.test(id)) throw Error('Invalid collection');
  const url = 'https://orien.network/api/market/collectables/media/' + id + '/activity.json';
  const history: Sale[] = [];
  let cursor: string | null = null;
  do {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 20_000);
    let page: Page;
    try {
      const res = await fetch(url + (cursor ? '?before=' + cursor : ''), {
        credentials: 'omit', signal: controller.signal,
      });
      if (!res.ok) throw Error('Sale history unavailable');
      page = await res.json();
    } finally { clearTimeout(timer); }
    if (page.next !== null && (!/^[1-9]\d*$/.test(page.next) || (cursor && BigInt(page.next) >= BigInt(cursor)))) {
      throw Error('Invalid page cursor');
    }
    for (const sale of page.sales) {
      if (!priceUnits(sale.units) || !Number.isSafeInteger(sale.at) || !Number.isInteger(sale.n)) throw Error('Invalid sale');
      history.push(sale);
    }
    cursor = page.next;
  } while (cursor);
  return history.sort((a, b) => b.at - a.at);
}

export function volume(sales: Sale[]) {
  const units = sales.reduce((sum, sale) => sum + BigInt(sale.units), 0n);
  const fraction = String(units % 1000000000n).padStart(9, '0').replace(/0+$/, '');
  return String(units / 1000000000n) + (fraction ? '.' + fraction : '');
}

export function owners(rows: CollectableRow[]) {
  const groups = new Map<string, { name: string; picture?: string | null; pieces: number[] }>();
  for (const {owner, picture, n} of rows) {
    if (!owner) continue;
    const group = groups.get(owner) ?? { name: owner, picture, pieces: [] as number[] };
    group.pieces.push(n);
    groups.set(owner, group);
  }
  return [...groups.values()].sort((a, b) => b.pieces.length - a.pieces.length || a.name.localeCompare(b.name));
}
