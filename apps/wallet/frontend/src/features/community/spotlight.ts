import type { Display } from '../../preferences.svelte.ts';

/** Time left until `ends`, in minutes up to an hour; past an hour, hours and
 *  the minutes over. To the nearest minute, so a clock a few seconds off
 *  still reads "60 min" for an hour just bought, but never 0 while on. */
export function left(ends: number, now: number) {
  const seconds = ends - now;
  const total = seconds > 0 ? Math.max(1, Math.round(seconds / 60)) : 0;
  return total <= 60 ? { hours: 0, minutes: total } : { hours: Math.floor(total / 60), minutes: total % 60 };
}

/** The line above a post in the spotlight: "Spotlight · 1 h 20 min left". */
export function countdown(ends: number, now: number, format: Display['format']) {
  const { hours, minutes } = left(ends, now);
  if (!hours) return format('Spotlight · {0} min left', minutes);
  return minutes ? format('Spotlight · {0} h {1} min left', hours, minutes) : format('Spotlight · {0} h left', hours);
}

/** In the spotlight dialog, while your own post is on top. */
export function yours(ends: number, now: number, format: Display['format']) {
  const { hours, minutes } = left(ends, now);
  if (!hours) return format('Your post is in the spotlight for {0} more min.', minutes);
  return minutes ? format('Your post is in the spotlight for {0} h {1} min more.', hours, minutes)
    : format('Your post is in the spotlight for {0} more hours.', hours);
}

/** Minutes until a time, rounded up: when the next spot opens. */
export const minutesUntil = (at: number, now: number) => Math.max(1, Math.ceil((at - now) / 60));
