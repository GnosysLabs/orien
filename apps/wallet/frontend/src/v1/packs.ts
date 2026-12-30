import words from 'virtual:v1-words';
import type { Pack } from '../labels.ts';

// The 1.x add-ons' languages, each read from its text the first time it's used
// (scripts/v1-lazy.ts). preferences.svelte.ts takes its packs from here.
const packs = Object.fromEntries(Object.entries(words).map(([code, [name, read]]) => [code, {
  name, get labels() { return read().labels; }, get looks() { return read().looks; }, get behind() { return read().behind; },
} satisfies Pack]));
(globalThis as { __ORIEN_PACKS__?: Record<string, Pack> }).__ORIEN_PACKS__ = packs;
