import type { Preferences } from '../preferences.svelte.ts';
import { packs } from './packs.svelte.ts';

export const key = 'orien-portal-appearance';
/** How the Portal looked last time. The first time, it speaks the browser's language; the one chosen on the website always counts. */
export function saved(): Partial<Preferences> {
  let kept: Partial<Preferences> = {};
  try { kept = JSON.parse(localStorage.getItem(key) ?? '{}') ?? {}; } catch { /* Appearance is optional. */ }
  const chosen = /(?:^|;\s*)orien_lang=([\w-]+)/.exec(document.cookie)?.[1];
  return { ...kept, language: chosen && chosen in packs ? chosen : kept.language ?? spoken(navigator.languages ?? []) };
}
export function spoken(languages: readonly string[]) {
  for (const tag of languages) {
    if (/^zh\b/i.test(tag)) return /hant|tw|hk|mo/i.test(tag) ? 'zh-TW' : 'zh';
    const code = tag.split('-')[0]!.toLowerCase();
    if (code in packs) return code;
  }
  return 'en';
}
