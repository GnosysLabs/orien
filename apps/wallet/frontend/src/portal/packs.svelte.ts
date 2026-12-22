import { load, names } from 'virtual:orien-packs';
import type { Pack } from '../labels.ts';

// The app carries all 15 languages. On a website that would be most of the download, so a language's
// words are fetched when it is first used; until they are here, the page shows English.
class Words implements Pack {
  name: string;
  private words = $state.raw<Pack>();
  private asked?: Promise<void>;
  private code: string;
  constructor(code: string) { this.code = code; this.name = names[code]!; }
  ready() {
    return this.asked ??= load[this.code]!().then(({ default: words }) => { this.words = words; }, () => { this.asked = undefined; });
  }
  private get pack() { if (!this.words) void this.ready(); return this.words; }
  get labels() { return this.pack?.labels ?? {}; }
  get looks() { return this.pack?.looks; }
  get behind() { return this.pack?.behind ?? 'Behind {0}'; }
}
export const packs = Object.fromEntries(Object.keys(names).map(code => [code, new Words(code)]));
// preferences.svelte.ts reads its packs from here in the Portal (vite.config.ts).
(globalThis as { __ORIEN_PACKS__?: Record<string, Pack> }).__ORIEN_PACKS__ = packs;
