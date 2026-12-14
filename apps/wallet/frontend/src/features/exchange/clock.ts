import type { Display } from '../../preferences.svelte.ts';
import { age } from '../../services/market.ts';

/** When something happened, as a list shows it: "4 h ago", then the date. */
export function ago(at: number, d: Display, now = Date.now() / 1000): string {
  const when = age(at, now);
  switch (when.kind) {
    case 'now': return d.t('just now');
    case 'minutes': return d.format('{0} min ago', when.n);
    case 'hours': return d.format('{0} h ago', when.n);
    default: return new Date(at * 1000).toLocaleDateString(d.settings.language, { month: 'short', day: 'numeric' });
  }
}
