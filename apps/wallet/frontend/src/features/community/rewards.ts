import sample from '../../../../ui/sounds/rays.wav?inline';
import type { Template } from '../../labels.ts';
import { newSales, type Rays } from '../../services/community.ts';

type Say = (key: Template, ...values: (number | string)[]) => string;
const english: Say = (key, ...values) => key.replace(/\{(\d+)\}/g, (_, i) => String(values[Number(i)]));

// Only the opaque IDs already announced and the chime preference persist.
// Never serialize names, post bodies, account IDs or amounts.
function seen(key: string) {
  try {
    const ids: unknown = JSON.parse(localStorage.getItem(key) || 'null');
    if (Array.isArray(ids)) return new Set<number>(ids.filter(Number.isSafeInteger));
  } catch { /* Private browsing */ }
}

export function enabled() {
  try { return localStorage.getItem('rays-chime') !== 'off'; }
  catch { return true; }
}

export function chime(on: boolean) {
  if (!on || document.hidden) return;
  const sound = new Audio(sample);
  sound.volume = 0.12;
  void sound.play().catch(() => { /* Autoplay may require a user gesture. */ });
}

/** What to tell someone about Rays that just came in or went out, in their language. */
export function rewards(previous: Rays | undefined, next: Rays, say: Say = english): { text: string; rays?: number } | undefined {
  const events = seen('rays-seen');
  const paid = seen('rays-paid-seen') ?? new Set<number>();
  const known = events ?? new Set(previous?.events.map(e => e.id));
  // Lucky wheel Rays already had the wheel's own celebration in Messages: they
  // count toward the balance but never pop up or chime a second time.
  const incoming = next.events.filter(e => e.status !== 'dropped' && e.kind !== 'wheel' && !known.has(e.id));
  const sold = newSales(previous, next);
  const received = Math.round([...incoming, ...sold].reduce((v, e) => v + e.rays, 0) * 100) / 100;
  const payout = next.payouts.find(p => p.at > Date.now()/1000 - 8*86400 && !paid.has(p.id));
  const gave = previous && next.gave?.find(e => !previous.gave?.some(old => old.id === e.id));
  for (const row of next.events) known.add(row.id);
  for (const row of next.payouts) paid.add(row.id);
  try {
    localStorage.setItem('rays-seen',JSON.stringify([...known].slice(-300)));
    localStorage.setItem('rays-paid-seen',JSON.stringify([...paid].slice(-30)));
  } catch { /* Use in-memory totals when storage is disabled. */ }
  if (payout && !previous?.payouts.some(p => p.id === payout.id)) {
    return { text: say(payout.status === 'paid' ? 'Cashed out {0} ORN for {1} Rays' : 'Cashing out {0} ORN for {1} Rays', payout.orn, payout.rays) };
  }
  // Rays that came in get their own pop-up; the words stay for screen readers.
  if ((events || previous) && received > 0) return { text: say('+{0} Rays', received), rays: received };
  if (gave) return { text: say('{0} Rays for {1}', gave.rays, gave.to) };
}
