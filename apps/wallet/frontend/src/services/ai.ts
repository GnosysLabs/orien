import { getContext, setContext } from 'svelte';
import type { Label } from '../labels.ts';

// Connect your AI (docs/connect-your-ai.md): what the desktop says about the AI apps on this
// computer, and the few things Settings may change. Every request answers the whole new state.
export type Leave = 'off' | 'ask' | 'on';
/** One this computer may have, or 'other': any app the person gave `line` to, there once it was connected. */
export type AiApp = {
  id: string; name: string; note?: string; found: boolean; connected: boolean;
  /** When it last did or read something, Unix seconds. Null until it has started once. */
  lastSeen: number | null;
};
/** What an AI is about to do, or did. The window writes the sentence (features/settings/ai.ts). */
export type Act = {
  kind: 'buy_order' | 'sell_order' | 'buy_now' | 'sell_now' | 'cancel' | 'reprice';
  /** Amounts as shown ("1,250.5"). */
  orn?: string; sol?: string;
  /**
   * SOL for one ORN, and what it was before a reprice. To buy or sell at once ("now") it is the
   * worst price accepted when the person is asked, and `orn` and `sol` what came of it once done.
   */
  price?: string; was?: string;
  /** Which kind of order is repriced or cancelled. */
  side?: 'buy' | 'sell';
};
export type Done = { at: number; app: string; act: Act; ok: boolean; why?: string };
export type AiState = {
  /** False in builds an AI app can't be connected to (Live, tests). */
  available: boolean;
  running: boolean;
  /** Trading was allowed, but the wallet was closed or Stop pressed since: it waits for the person again. */
  needsApproval: boolean;
  trade: Leave;
  solDay: string; ornDay: string; solUsed: string; ornUsed: string;
  /** The wallet trading is for. */
  wallet: { name: string; address: string } | null;
  apps: AiApp[];
  /** What another app needs to start this wallet's side of the connection. */
  line: { command: string; args: string[] };
  /** Newest first. */
  log: Done[];
};
export type Allowance = Pick<AiState, 'trade' | 'solDay' | 'ornDay'>;
export type AiRequest =
  | { kind: 'state' }
  | { kind: 'connect' | 'disconnect'; app: string }
  | ({ kind: 'allow' } & Allowance)
  | { kind: 'stop' }
  | { kind: 'start' };
export interface AiClient { request(request: AiRequest): Promise<AiState> }

/** One question to the person: `app` wants to do `act`. */
export type Ask = { id: number; app: string; act: Act };
export type AskHost = {
  /** Waits for a question newer than `after`; null when none came for a while. */
  next(after: number): Promise<Ask | null>;
  /** The questions still waiting: one the native side gave up on is gone. */
  open(): Promise<number[]>;
  answer(id: number, allow: boolean): Promise<void>;
};

// Settings sits deep inside the page: the desktop hands it the client this way.
const KEY = 'orien-ai';
export const provideAi = (client: AiClient | undefined) => setContext(KEY, client);
export const useAi = () => getContext<AiClient | undefined>(KEY);

/** What to say when a request failed, or nothing when the person changed their mind. `say` puts it in their language. */
export function aiProblem(error: unknown, say: (text: string) => string): string {
  if (error === 'cancelled') return '';
  if (error === 'locked') return say('Unlock your wallet to continue.' satisfies Label);
  if (typeof error !== 'string' || !error) return say('That didn’t work. Try again.' satisfies Label);
  return /unknown command|not found|not allowed/i.test(error) && error.includes('ai_')
    ? say('Open the latest Wallet 2.0 desktop build to use these settings.' satisfies Label) : say(error);
}
