// Reuse the web Explorer's wire types and exact, integer-based ORN formatter.
// The desktop uses its own authenticated, fixed-route transport.
import type { AddressInfo, Checkpoint, CheckpointInfo, Overview, Top } from '../../../../../web/src/lib/explorer-data.ts';
export { orn, hashrate, stakeOf, entryTitle, entryValidator, isExchange, ownPayment } from '../../../../../web/src/lib/explorer-data.ts';
export type { AddressInfo, Checkpoint, CheckpointInfo, Overview, Top };

export type Target = { kind: 'address'; address: string } | { kind: 'checkpoint'; epoch: number };
export type Route = Target | { kind: 'overview' };
export type Query = Route | { kind: 'top' } | { kind: 'checkpoints'; before: number };
export type ExplorerRead = (query: Query | { kind: 'names'; addresses: string[] }) => Promise<unknown>;
export type Data = {
  overview: Overview;
  top: Top;
  checkpoints: { checkpoints: Checkpoint[]; more: boolean };
  address: AddressInfo;
  checkpoint: CheckpointInfo;
};

export function searchTarget(text: string): Target | undefined {
  const value = text.trim();
  if (/^[0-9a-f]{64}$/i.test(value)) return { kind: 'address', address: value.toLowerCase() };
  if (/^#?\d{1,12}$/.test(value)) return { kind: 'checkpoint', epoch: Number(value.replace('#', '')) };
}

// Validate the destination before displaying a response or attaching its links.
export async function loadPage<Q extends Query>(read: ExplorerRead, query: Q): Promise<Data[Q['kind']]> {
  const value = await read(query);
  if (!value || typeof value !== 'object') throw 'unavailable';
  const data = value as Partial<Overview & Top & CheckpointInfo & AddressInfo>;
  switch (query.kind) {
    case 'overview':
      if (!Number.isSafeInteger(data.epoch) || !Array.isArray(data.validators) || !Array.isArray(data.checkpoints)) throw 'unavailable';
      break;
    case 'top':
      if (!Array.isArray(data.holders)) throw 'unavailable';
      break;
    case 'checkpoints':
      if (!Array.isArray(data.checkpoints) || data.checkpoints.some(c => c.epoch >= query.before)) throw 'unavailable';
      break;
    case 'address':
      if (data.address !== query.address || !Array.isArray(data.activity)) throw 'unavailable';
      break;
    case 'checkpoint':
      if (data.checkpoint?.epoch !== query.epoch || !Array.isArray(data.validators)) throw 'unavailable';
      break;
  }
  return value as Data[Q['kind']];
}

export function shortAddress(address: string) {
  return address.slice(0, 10) + '…' + address.slice(-8);
}

export function dateTime(seconds: number, language: string) {
  return new Date(seconds * 1000).toLocaleString(language, {
    month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit',
    year: new Date(seconds * 1000).getFullYear() === new Date().getFullYear() ? undefined : 'numeric',
  });
}
