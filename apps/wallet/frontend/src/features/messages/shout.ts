import type { Label, Template } from '../../labels.ts';
import type { ShoutInfo } from '../../services/messages.ts';
import { problem } from './model.ts';

/** What a shout costs until the Market says: 50 Rays, for 5 minutes. */
export const SHOUT_RAYS = 50;
export const SHOUT_MINUTES = 5;
/** Said when the Market can't shout yet (an older Market, without the routes). */
export const notOpen = "Shout isn't open on Orien Network yet.";

/** Seconds as m:ss, for a shout's countdown. */
export function shoutClock(seconds: number) {
  const s = Math.max(0, Math.ceil(seconds));
  return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0');
}

/** The Rays a shout costs you: none for the free accounts. */
export function shoutRays(info?: Pick<ShoutInfo, 'price' | 'free'> | null) {
  if (info?.free) return 0;
  const price = Number(info?.price ?? SHOUT_RAYS);
  return Number.isFinite(price) && price >= 0 ? price : SHOUT_RAYS;
}

/** "50 Rays", or "Free". */
export function shoutPrice(rays: number, t: (key: Label) => string, format: (key: Template, ...values: (string | number)[]) => string) {
  return rays ? format('{0} Rays', rays) : t('Free');
}

/** Why a shout couldn't start, as a label. A missing route means the Market can't shout yet. */
export function shoutProblem(error: unknown) {
  return error === 'not-found' ? notOpen : problem(error);
}
