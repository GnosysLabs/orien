import sample from '../../../../ui/sounds/rays.wav?inline';
import type { Rays } from '../../services/community.ts';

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

export function rewards(previous: Rays | undefined, next: Rays) {
  const events = seen('rays-seen');
  const paid = seen('rays-paid-seen') ?? new Set<number>();
  const known = events ?? new Set(previous?.events.map(e => e.id));
  const incoming = next.events.filter(e => e.status !== 'dropped' && !known.has(e.id));
  const received = incoming.reduce((v, e) => v + e.rays, 0);
  const payout = next.payouts.find(p => p.at > Date.now()/1000 - 8*86400 && !paid.has(p.id));
  const gave = previous && next.gave?.find(e => !previous.gave?.some(old => old.id === e.id));
  for (const row of next.events) known.add(row.id);
  for (const row of next.payouts) paid.add(row.id);
  try {
    localStorage.setItem('rays-seen',JSON.stringify([...known].slice(-300)));
    localStorage.setItem('rays-paid-seen',JSON.stringify([...paid].slice(-30)));
  } catch { /* Use in-memory totals when storage is disabled. */ }
  if (payout && !previous?.payouts.some(p => p.id === payout.id)) {
    return (payout.status === 'paid' ? 'Cashed out ' : 'Cashing out ') + payout.orn + ' ORN for ' + payout.rays + ' Rays';
  }
  if ((events || previous) && received > 0) return '+' + received.toLocaleString() + ' Rays';
  if (gave) return gave.rays + ' Rays for ' + gave.to;
}
