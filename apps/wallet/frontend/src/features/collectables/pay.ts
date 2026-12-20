import type { ExplorerRead } from '../../services/explorer.ts';

export type Receipt = { from: string; seq: number };
export type Pay = {
  password: () => boolean;
  prepare: () => Promise<Receipt>;
  send: (to: string, orn: string, password: string | null, expected: Receipt) => Promise<Receipt>;
  explore: ExplorerRead;
};

export type Purchase = Receipt & {
  to: string; units: number; until: number; confirmed: boolean;
};

const address = (v: string) => typeof v === 'string' && /^[0-9a-f]{64}$/.test(v);
function valid(p: Purchase) {
  return address(p.from) && address(p.to) && p.from !== p.to && Number.isSafeInteger(p.seq) && p.seq >= 0
    && Number.isSafeInteger(p.units) && p.units > 0 && Number.isSafeInteger(p.until) && typeof p.confirmed === 'boolean';
}

// One journal entry per Market account and piece, shared by profile and
// gallery. Never persist a password. Fail closed if storage is unavailable.
export function checkout(viewer: number, collection: string, n: number, storage: Storage) {
  const key = `orien.collectable.pending.${viewer}.${collection}.${n}`;
  function read(): Purchase | undefined {
    const raw = storage.getItem(key);
    if (raw === null) return;
    const p = JSON.parse(raw);
    if (!p || !valid(p)) throw new Error('Invalid purchase record');
    return p;
  }
  function save(p: Purchase) {
    if (!valid(p)) throw new Error('Invalid purchase');
    const data = JSON.stringify(p);
    storage.setItem(key, data);
    if (storage.getItem(key) !== data) throw new Error('Could not save purchase');
  }
  function matches(p: Purchase) {
    const saved = read();
    return saved && saved.from === p.from && saved.seq === p.seq && saved.to === p.to && saved.units === p.units;
  }
  return {
    read,
    begin(p: Purchase) {
      if (read() || p.confirmed || Date.now() >= p.until * 1000) throw new Error('Checkout unavailable');
      save(p);
    },
    confirm(p: Purchase, receipt: Receipt) {
      if (!matches(p) || receipt.from !== p.from || receipt.seq !== p.seq) throw new Error('Unexpected payment receipt');
      save({ ...p, confirmed: true });
    },
    clear(p: Purchase) {
      if (matches(p)) storage.removeItem(key);
    },
  };
}

// An interrupted native call is ambiguous. The sequence alone is not proof
// of payment. Recover only a matching outgoing transfer, never sign again.
export async function settled(p: Purchase, explore?: ExplorerRead) {
  if (p.confirmed) return true;
  if (!explore) return false;
  const result = await explore({ kind: 'address', address: p.from }) as {
    address: string; activity: { kind: string; seq?: number; counterparty: string; amount: string }[];
  };
  return result?.address === p.from && Array.isArray(result.activity) && result.activity.some(
    e => e.kind === 'sent' && e.seq === p.seq && e.counterparty === p.to && e.amount === String(p.units));
}
