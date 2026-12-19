import type { Evo, Mood, Stage } from '../features/pets/orien.ts';
import type { Outfit } from '../features/pets/outfits.ts';

// An Orien: the AI pet adopted in Messages. The Market keeps it; these are
// the shapes it sends.

export type PetMessage = { id: number; mine: boolean; body: string; kind: 'text' | 'note'; at: number };
/** What it has on is bought in the Rays shop and dressed in its chat. */
export type PetFace = { seed: number; stage: Stage; evo?: Evo; owner?: string | null; outfit?: Outfit | null };
/** The light view in the Messages list. */
export type PetSummary = { name: string | null; seed: number; stage: Stage; evo?: Evo; mood: Mood; last: PetMessage | null; unread: boolean;
  outfit?: Outfit | null };
export type Pet = PetSummary & {
  account: number | null; traits: string[]; likes: string[]; next: { stage: Stage; days: number } | null;
  battle_level?: number; battle_xp?: number; level_xp?: number; next_xp?: number | null;
  fed_days: number; meals: number; fed_today: boolean; can_feed: boolean; full: boolean; chat: boolean; dozing: boolean;
  hatched: number; said: number; limit: number;
  /** What it remembers about you: one document it keeps rewriting as you
   *  chat, "" while it knows nothing yet. Lines starting "- " are points;
   *  other lines are short section headings; blank lines part sections. */
  memory: string;
  /** When it last rewrote it, in unix seconds. */
  memory_at: number | null;
  /** The old list of facts, still sent for apps from before; unused here. */
  facts?: { id: number; fact: string }[];
};
/** The Market still sends ORN prices, its wallet, verified wallets and a
 *  waiting ORN order for older apps; an Orien takes Rays only, so this app
 *  reads none of them. */
export type PetState = {
  pet: Pet | null; free: boolean;
  /** In Rays. A Market from before an Orien took Rays only names no `rays`
   *  prices: then nothing can be paid here. */
  prices: { packs: { meals: number; rays?: number }[]; rays?: { adopt: number; meal: number;
    /** The next egg when they already have an Orien; null once the house is full. */
    egg?: number | null; eggs?: number[];
    /** The last free spot is kept for an egg from a nest, so another Orien can't be adopted into it. */
    egg_waiting?: boolean } };
  /** The other Oriens living in their house. A Market from before houses sends none. */
  home?: HomePet[];
  /** Spots in the house, the one in Messages counted. */
  house?: { size: number; used: number; count?: number; max?: number; price?: number | null };
  /** Settled Rays that can pay, and why they can't if they can't. */
  rays?: { balance: number; on_hold: number; reason: string | null };
};
/** An Orien living at home, not the one in Messages. */
export type HomePet = {
  id: number; name: string | null; seed: number; stage: Stage; evo?: Evo; mood: Mood; fed_today: boolean; can_feed: boolean; fed_days: number;
  battle_level?: number; battle_xp?: number; level_xp?: number; next_xp?: number | null;
  /** What it has on: each Orien keeps its own. A Market from before that sends none. */
  outfit?: Outfit | null;
};
export type PetSaid = { messages: PetMessage[]; state: PetState };

/** The owner's clock: minutes behind UTC, as the Market counts days by it. */
export const zone = () => new Date().getTimezoneOffset();
