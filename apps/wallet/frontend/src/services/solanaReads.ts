import type { Asset } from './wallet.ts';
import type { TransferReceipt } from './payments.ts';

/** A balance as one Solana service had it: `slot` says how far along Solana was there. */
export type SolanaBalance = Pick<Asset, 'unit' | 'balance'> & { slot?: number | null; at?: number };

/** How long a balance is kept over one from an earlier slot. */
const KEPT = 120_000;

/**
 * The balances to show once `next` is read. The free Solana services aren't
 * equally far along, so an answer can be older than the one on screen, and
 * would undo a payment that already shows. For a while only: a service
 * that is wrong about its slot can't hold an old balance for long.
 */
export function newerBalances(held: readonly SolanaBalance[] | undefined, next: readonly SolanaBalance[], now = Date.now()) {
  return next.map((asset): SolanaBalance => {
    const old = held?.find(({ unit }) => unit === asset.unit);
    const older = !!old?.slot && !!asset.slot && asset.slot < old.slot;
    return older && old.balance !== null && asset.balance !== null && now - (old.at ?? 0) < KEPT ? old : { ...asset, at: now };
  });
}

/**
 * Follows a payment that was just sent until Solana is done with it, and
 * calls `changed` each time it gets further: the balance falls only once
 * the payment is confirmed, seconds after it was sent. Doesn't depend on
 * the window it was sent from, which may close before.
 */
export async function followTransfer(sent: TransferReceipt, status: () => Promise<TransferReceipt | null>, changed: () => void,
  wanted: () => boolean, wait = (ms: number) => new Promise<void>(done => setTimeout(done, ms))) {
  let { state } = sent;
  // Four minutes: an unsent payment expires within two.
  for (let tries = 0; tries < 80 && (state === 'pending' || state === 'confirmed'); tries++) {
    await wait(tries < 5 ? 1500 : 3500);
    if (!wanted()) return;
    // One failed check says nothing about the payment: ask again.
    const now = await status().catch(() => undefined);
    if (!wanted() || now === null || (now && now.signature !== sent.signature)) return;
    if (now && now.state !== state) {
      state = now.state;
      changed();
    }
  }
}
