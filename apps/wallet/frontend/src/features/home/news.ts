// The little "Now open" sign beside Exchange in the sidebar. It is news, so it
// goes once the Exchange has been opened on this device, or two weeks after it
// was first shown, whichever comes first.

export const SIGN_DAYS = 14;

/** What this device remembers about the sign. */
export interface Sign { since?: number; seen?: boolean }

/** Whether the sign still shows at `now`. Before it was ever shown it does. */
export function signShows(kept: Sign, now: number): boolean {
  if (kept.seen) return false;
  return kept.since === undefined || now - kept.since < SIGN_DAYS * 86_400_000;
}

/** Reads what was kept, tolerating anything odd in storage. */
export function readSign(text: string | null): Sign {
  try {
    const value: unknown = JSON.parse(text ?? '{}');
    if (!value || typeof value !== 'object') return {};
    const { since, seen } = value as Record<string, unknown>;
    return { since: typeof since === 'number' && Number.isFinite(since) ? since : undefined, seen: seen === true };
  } catch { return {}; }
}
