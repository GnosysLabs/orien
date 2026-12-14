import { readSign, signShows, type Sign } from './news.ts';

const key = 'ex-now-open';
let kept = $state<Sign>(load());

function load(): Sign {
  try { return readSign(localStorage.getItem(key)); } catch { return {}; }
}
function keep(next: Sign) {
  kept = next;
  try { localStorage.setItem(key, JSON.stringify(next)); } catch { /* Shown again next time. */ }
}

/** The "Now open" sign on the Exchange link. */
export const exchangeSign = {
  get shows() { return signShows(kept, Date.now()); },
  /** The sign is on screen: its two weeks start now, if they haven't already. */
  shown() { if (kept.since === undefined && !kept.seen) keep({ ...kept, since: Date.now() }); },
  /** The Exchange was opened: the sign has done its job. */
  seen() { if (!kept.seen) keep({ ...kept, seen: true }); },
};
