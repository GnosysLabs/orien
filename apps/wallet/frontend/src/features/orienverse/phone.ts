import type { Project, Projects } from './world.ts';

// Only the operations used by this screen are exposed by the phone shell.
export interface PhoneVillage {
  shareSheet: boolean;
  help: (district: number, project: Project, day: number) => Promise<Projects>;
  save: (png: string) => Promise<boolean>;
  check: (to: 'chat' | 'community') => Promise<{ id: number; verified: boolean; banned?: boolean } | null>;
  upload: (png: string) => Promise<string>;
  post: (to: 'chat' | 'community', body: string, name: string) => Promise<boolean>;
}
