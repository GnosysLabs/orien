import type { Design } from './personal.ts';

export type Impression = { name: string; design: Design; note: string };
export type Partner = Impression & { key: string };
export type PublicPages = {
  achievements?: string[];
  awards: Record<string, number | null>;
  received: { stamp: Pick<Impression, 'name' | 'design'>; day: number }[];
};
export type Encounter = { id: number; profile: string; mine: Impression; theirs: Partner; time: number };

export function region(stamp: Impression, regions: Intl.DisplayNames) {
  return stamp.design.country ? regions.of(stamp.design.country) : undefined;
}


export type StampRequest = {
  id: number; other: number; name: string; incoming: boolean; offer: Impression; expires: number;
};
export type Journal = {
  achievements?: string[];
  unreadStamps?: string[];
  settings?: { design: Design | null; cover: string; revision: number };
  discoveries?: import('./achievements.ts').DiscoveryProgress;
  makers?: import('./achievements.ts').MakerProgress;
  orienverse?: import('./achievements.ts').OrienverseProgress;
  life?: import('./achievements.ts').LifeAwards;
  viewer: number; enabled: boolean; now: number; history: Encounter[]; requests: StampRequest[];
};
export type StampChange =
  | { action: 'send'; to: number; design: Design; note: string; publish: true }
  | { action: 'accept'; id: number; design: Design; note: string; publish: true }
  | { action: 'cancel' | 'decline'; id: number }
  | { action: 'save_design'; design: Design; revision: number; existing: boolean; publish: true }
  | { action: 'cover'; cover: string; revision: number }
  | { action: 'viewed'; stamp: string }
  | { action: 'saved_seal'; existing: boolean }
  | { action: 'night_shift'; district: number; ticket: string }
  | { action: 'preference'; enabled: boolean };
