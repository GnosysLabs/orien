import { getContext, setContext } from 'svelte';
import type { Label } from '../labels.ts';

// Connect your AI (docs/connect-your-ai.md): what the desktop says about the AI apps on this
// computer, and the few things Settings may change. Every request answers the whole new state.
/** One this computer may have, or 'other': any app the person gave `line` to, there once it was connected. */
export type AiApp = {
  id: string; name: string; note?: string; found: boolean; connected: boolean;
  /** When it last did or read something, Unix seconds. Null until it has started once. */
  lastSeen: number | null;
};
/** What an AI is about to do, or did. The window writes the sentence (features/settings/ai.ts). */
export type Act = {
  kind: 'buy_order' | 'sell_order' | 'buy_now' | 'sell_now' | 'cancel' | 'reprice'
    | 'post' | 'reply' | 'quote' | 'react' | 'repost' | 'delete_post' | 'upload_video' | 'edit_video';
  /** Amounts as shown ("1,250.5"). */
  orn?: string; sol?: string;
  /**
   * SOL for one ORN, and what it was before a reprice. To buy or sell at once ("now") it is the
   * worst price accepted when the person is asked, and `orn` and `sol` what came of it once done.
   */
  price?: string; was?: string;
  /** Which kind of order is repriced or cancelled. */
  side?: 'buy' | 'sell';
  /** A sell order that locks its ORN until they sell or it is cancelled, or one repriced that did and stays locked. */
  locked?: boolean;
  /** The price is far from what ORN traded at lately: `recent` SOL for one ORN. Said on its line when the person is asked. */
  far?: 'above' | 'below'; recent?: string;
  /** The words posted, or a video's title. */
  text?: string;
  /** Whose post it is. */
  name?: string;
  emoji?: string; pictures?: number;
  /** The pictures or the video taken from this computer: each one's full path. */
  files?: string[];
};
export type Done = { at: number; app: string; act: Act; ok: boolean; why?: string };
export type AiState = {
  /** False in builds an AI app can't be connected to (Live, tests). */
  available: boolean;
  running: boolean;
  /** It may trade. The person allows each change of an order first; only a cancel goes without. */
  trade: boolean;
  /** It may read Community, and post there: the person sees everything but reactions before it goes out. */
  community: boolean;
  apps: AiApp[];
  /** What another app needs to start this wallet's side of the connection. */
  line: { command: string; args: string[] };
  /** Newest first. */
  log: Done[];
};
export type AiRequest =
  | { kind: 'state' }
  | { kind: 'connect' | 'disconnect'; app: string }
  | { kind: 'trade' | 'community'; on: boolean }
  | { kind: 'stop' }
  | { kind: 'start' };
export interface AiClient { request(request: AiRequest): Promise<AiState> }

/**
 * One question to the person: `app` wants to do these, in this order. More than one is a list with one
 * OK. `wallet` is the name of the one they trade with, given when there are several.
 */
export type Ask = { id: number; app: string; wallet?: string; acts: Act[] };
/**
 * How far the changes of one yes are, in the order they are made. `listing`: placed, and on its way to the
 * order book. `not`: it wasn't made, and `why`.
 */
export type Progress = { id: number; app: string; parts: { act: Act; state: 'waiting' | 'doing' | 'listing' | 'done' | 'not'; why?: string | null }[] };
export type AskHost = {
  /** Waits for a question newer than `after`; null when none came for a while. */
  next(after: number): Promise<Ask | null>;
  /** The questions still waiting: one the native side gave up on is gone. */
  open(): Promise<number[]>;
  /**
   * `skip`: the places in `acts` (from 0) the person took out of the list. `words`: by place, what a
   * post, reply or quote is to say instead, where the person changed it.
   */
  answer(id: number, allow: boolean, skip?: number[], words?: Record<number, string>): Promise<void>;
  /** What the person allowed since the wallet was opened, the oldest first, as far as it is now. */
  progress(): Promise<Progress[]>;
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
