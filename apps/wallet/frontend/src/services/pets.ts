import type { Mood, Stage } from '../features/pets/orien.ts';
import type { Outfit } from '../features/pets/outfits.ts';

// An Orien: the AI pet adopted in Messages. The Market keeps it; these are
// the shapes it sends.

export type PetMessage = { id: number; mine: boolean; body: string; kind: 'text' | 'note'; at: number };
/** What it has on is bought in the Rays shop and dressed in its chat. */
export type PetFace = { seed: number; stage: Stage; owner?: string | null; outfit?: Outfit | null };
/** The light view in the Messages list. */
export type PetSummary = { name: string | null; seed: number; stage: Stage; mood: Mood; last: PetMessage | null; unread: boolean;
  outfit?: Outfit | null };
export type Pet = PetSummary & {
  account: number | null; traits: string[]; likes: string[]; next: { stage: Stage; days: number } | null;
  fed_days: number; meals: number; fed_today: boolean; can_feed: boolean; full: boolean; chat: boolean; dozing: boolean;
  hatched: number; facts: { id: number; fact: string }[]; said: number; limit: number;
};
export type PetOrder = {
  id: number; kind: 'adopt' | 'food'; meals: number; from: string; seq: number; pay_to: string | null; amount: number;
  orn: string; status: 'waiting' | 'done' | 'refunded' | 'expired' | string; paid: string | null; created: number; expires: number;
  refund: { orn: string; sent: boolean } | null;
};
export type PetState = {
  pet: Pet | null; pay_to: string | null; free: boolean; wallets: string[];
  /** In ORN, and in Rays where the Market takes Rays too (one Ray for each ORN). */
  prices: { adopt: string; meal: string; packs: { meals: number; orn: string; rays?: number }[]; rays?: { adopt: number; meal: number } };
  /** Settled Rays that can pay, and why they can't if they can't. Missing
   *  from a Market that takes ORN only. */
  rays?: { balance: number; on_hold: number; reason: string | null };
  waiting: PetOrder | null;
};
export type PetSaid = { messages: PetMessage[]; state: PetState };

/** The owner's clock: minutes behind UTC, as the Market counts days by it. */
export const zone = () => new Date().getTimezoneOffset();
