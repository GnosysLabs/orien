// An app asks the person to pay in Rays (src-tauri/src/rays_pay.rs).
export type RaysAsk = {
  id: number;
  app: { name: string; icon: string | null };
  rays: number;
  /** What it's for, in the app's words. */
  item: string;
  /** Who gets the Rays. Null only in a test. */
  developer: { name: string; picture: string | null } | null;
  balance: number;
  /** The developer trying their own app: nothing moves. */
  test: boolean;
  /** Why they can't pay it: not enough Rays, or more than apps may take in a day. */
  short: 'rays' | 'today' | null;
};
export type RaysAskHost = {
  /** Waits for a question newer than `after`; null when none came for a while. */
  next(after: number): Promise<RaysAsk | null>;
  /** The questions still waiting: one whose app closed is gone. */
  open(): Promise<number[]>;
  answer(id: number, yes: boolean): Promise<void>;
};
/** The Rays they'd still need for it. */
export const raysMissing = (ask: Pick<RaysAsk, 'rays' | 'balance'>) => Math.max(1, Math.ceil(ask.rays - ask.balance));
