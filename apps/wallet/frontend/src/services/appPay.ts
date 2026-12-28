// An app asks the person to pay in Rays or ORN (src-tauri/src/rays_pay.rs).
type Ask = {
  id: number;
  app: { name: string; icon: string | null };
  /** What it's for, in the app's words. Always there for Rays. */
  item: string;
};
export type RaysAsk = Ask & {
  kind: 'rays';
  rays: number;
  /** Who gets the Rays. Null only in a test. */
  developer: { name: string; picture: string | null } | null;
  balance: number;
  /** The developer trying their own app: nothing moves. */
  test: boolean;
  /** Why they can't pay it: not enough Rays, or more than apps may take in a day. */
  short: 'rays' | 'today' | null;
};
/** Amounts are exact and finished, such as "1,250.5". */
export type OrnAsk = Ask & {
  kind: 'orn';
  amount: string;
  fee: string;
  total: string;
  /** The Orien address it goes to, which the app chose. */
  to: string;
  /** What this person knows the address as, if they do. */
  name: string | null;
  /** The name of the wallet that pays. */
  wallet: string;
  /** Not enough ORN for it and its fee, and how much more it takes. */
  short: 'orn' | null;
  missing: string | null;
  /** The same yes signs them in to the app. */
  signsIn: boolean;
  /** Loaded from a folder in Developer Mode. The ORN is real all the same. */
  dev: boolean;
};
export type PayAsk = RaysAsk | OrnAsk;
export type PayAskHost = {
  /** Waits for a question newer than `after`; null when none came for a while. */
  next(after: number): Promise<PayAsk | null>;
  /**
   * The questions still waiting: one whose app closed is gone. ORN said yes to
   * stays until the payment is final or has failed.
   */
  open(): Promise<number[]>;
  answer(id: number, yes: boolean): Promise<void>;
};
/** The Rays they'd still need for it. */
export const raysMissing = (ask: Pick<RaysAsk, 'rays' | 'balance'>) => Math.max(1, Math.ceil(ask.rays - ask.balance));
/** An address as the system's own approval shows it: both ends, never a name alone. */
export const payAddress = (address: string) => address.length > 24 ? address.slice(0, 8) + '…' + address.slice(-6) : address;
