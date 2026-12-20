// How a phone pays for a collectable. The 1.x app owns the wallet there, so it hands the
// page this instead of the 2.0 wallet's `Tip`.
export type Pay = {
  /** Whether the wallet's password has to be typed (otherwise the device opens it). */
  password: () => boolean;
  /** Sends ORN (a decimal string) to a wallet. Rejects with a sentence when nothing was sent;
   *  otherwise says who paid and which payment it was. */
  send: (to: string, orn: string, password: string | null) => Promise<{ from: string; seq: number }>;
};
