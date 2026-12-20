// Only a few clips play at once: decoding a dozen videos together is what makes a
// grid laggy. The ones most on screen play; the rest wait on their first frame and
// take a turn as soon as they scroll more into view.

// Phones have far fewer video decoders and less memory than computers: past a few
// at once, an iPhone starts blanking the page.
const MAX_PLAYING = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches ? 4 : 10;

type Entry = { ratio: number; set: (on: boolean) => void; on: boolean };
const entries = new Map<symbol, Entry>();

function rebalance() {
  const ranked = [...entries.values()].filter(e => e.ratio > 0).sort((a, b) => b.ratio - a.ratio);
  const winners = new Set(ranked.slice(0, MAX_PLAYING));
  for (const e of entries.values()) {
    const on = winners.has(e);
    if (on !== e.on) { e.on = on; e.set(on); }
  }
}

export function join(set: (on: boolean) => void) {
  const id = Symbol();
  entries.set(id, { ratio: 0, set, on: false });
  return {
    seen(ratio: number) { const e = entries.get(id); if (e) { e.ratio = ratio; rebalance(); } },
    leave() { entries.delete(id); rebalance(); },
  };
}
