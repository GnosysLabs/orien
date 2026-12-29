// Which messages to ask the Market to translate, and when to ask again. An
// answer can leave messages out (the translator was slow, busy or failed),
// and a whole request can fail: those stay open and are asked for again,
// soon at first, then less and less often.
const SOON = 5_000;
const RARELY = 300_000;

export class Asking {
  private tried = new Map<string, { times: number; next: number }>();
  private now: () => number;
  constructor(now: () => number = Date.now) { this.now = now; }

  /** Whether `key` can be asked for now: not on its way, and not just tried. */
  due(key: string) { return (this.tried.get(key)?.next ?? 0) <= this.now(); }

  sent(keys: string[]) {
    for (const key of keys) this.tried.set(key, { times: this.tried.get(key)?.times ?? 0, next: Infinity });
  }

  /** Takes in the answer to `asked` (each key with its ID): what it says about each one, null being
   *  "already in this language". Left out, or no answer at all, waits for its next turn. */
  answered<T>(asked: [string, number][], answer?: Record<number, T | null>): [string, T | null][] {
    return asked.flatMap(([key, id]): [string, T | null][] => {
      const said = answer?.[id];
      if (said !== undefined) { this.tried.delete(key); return [[key, said]]; }
      const times = (this.tried.get(key)?.times ?? 0) + 1;
      this.tried.set(key, { times, next: this.now() + Math.min(SOON * 2 ** (times - 1), RARELY) });
      return [];
    });
  }

  /** How long until one of `keys` that is still open can be asked for again; undefined when none is. */
  wait(keys: string[]) {
    const next = Math.min(...keys.map(key => this.tried.get(key)?.next ?? Infinity));
    return next === Infinity ? undefined : Math.max(0, next - this.now());
  }

  clear() { this.tried.clear(); }
}
