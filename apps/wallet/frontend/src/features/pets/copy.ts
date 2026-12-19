import type { Display } from '../../preferences.svelte.ts';
import { labels, type Template } from '../../labels.ts';
import { pending } from '../../labels-pending.ts';

// Orien Network answers nesting, extra houses and the Carnival Arena in its own English
// (crates/market/src/pets/nesting.rs, pets/house.rs and battle/arena.rs). A sentence that is a
// label is said in the person's language. One that carries a number is matched by its template
// and keeps the value. Anything else is shown as it came.
export const marketTemplates: Template[] = [
  'Needs {0} fed days ({1} so far)',
  'Has nested {0} times, the most allowed',
  'Not enough ready Rays. You need {0} Rays to nest.',
  'You already have the maximum of {0} houses.',
  'Not enough ready Rays. You need {0} Rays for an extra house.',
  "You can't use Rays right now: {0}.",
];

const known = new Set<string>([...labels, ...pending]);
// Each template's values stand in the order {0}, {1}, so the captures line up with them.
const patterns = marketTemplates.map(template => [
  new RegExp('^' + template.replace(/[.*+?^$()|[\]\\]/g, '\\$&').replace(/\{\d+\}/g, '(.+?)') + '$'),
  template,
] as const);

const AUTH_ERROR = /^sign in (required|first)|^signin:|^(signed-out|account-changed|locked)$/i;

function knownText(said: string, t: Display['t']): string | null {
  if (known.has(said)) return t(said as Parameters<Display['t']>[0]);
  if (said && said[0] !== said[0]!.toLowerCase()) {
    const lower = said[0]!.toLowerCase() + said.slice(1);
    if (known.has(lower)) return t(lower as Parameters<Display['t']>[0]);
  }
  return null;
}

export function marketMessage(text: string, t: Display['t'], format: Display['format']) {
  // The phone app adds a full stop to a refusal that has none, so a reason
  // the Market wrote without one is also tried as it was sent.
  for (const said of text.endsWith('.') ? [text, text.slice(0, -1)] : [text]) {
    const direct = knownText(said, t);
    if (direct !== null) return direct;
    for (const [pattern, template] of patterns) {
      const match = pattern.exec(said);
      // A value that is itself one of Orien Network's phrases (a reason) is said in the person's language too.
      if (match) return format(template, ...match.slice(1).map(value => knownText(value, t) ?? value));
    }
  }
  return text;
}

export function marketError(error: unknown, t: Display['t'], format: Display['format'], fallback?: string): string {
  const text = typeof error === 'string' ? error : (error as { message?: string } | null)?.message;
  if (!text) return fallback ?? marketMessage(String(error), t, format);
  // The desktop app's words for it, then the phone app's.
  if (AUTH_ERROR.test(text)) return t('Sign in to Orien first, then try again.');
  return marketMessage(text, t, format);
}
