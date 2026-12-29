// Emoji reactions show the moment they're tapped, before the Market answers.
// The Market only flips a reaction, so this keeps what the person wants for
// each one and lays it over whatever the chat last read: a read that lands
// halfway, or was asked for before the Market's answer, can't undo a tap.
// Shared by Wallet 2.0 and the phones (OrienV1.ReactionTaps). Super
// reactions cost Rays and never go through here.

export type TapChip = { emoji: string; count: number; me?: boolean; mine?: boolean; names?: string[]; super_me?: boolean };
type Tap = {
  id: string | number; emoji: string;
  /** What shows, and what the Market has, as far as this app knows. */
  want: boolean; truth: boolean;
  /** The Market has answered at least once. */
  known: boolean;
  running?: Promise<void>;
  /** When the last answer came. */
  at: number;
};

/** A read that disagrees this long after the answer is a change made elsewhere. */
const TRUST = 30_000;
const given = (chip?: TapChip) => !!(chip?.me || chip?.mine);
const find = <C extends TapChip>(chips: C[], emoji: string) => chips.find(chip => chip.emoji === emoji);

/** The chips with your own reaction on or off. Already so: the same list. */
export function withReaction<C extends TapChip>(chips: C[], emoji: string, on: boolean, you?: string): C[] {
  const old = find(chips, emoji);
  if (given(old) === on || old?.super_me) return chips;
  if (!old) return [...chips, { emoji, count: 1, me: true, ...you ? { names: [you] } : {} } as C];
  if (!on && old.count <= 1) return chips.filter(chip => chip !== old);
  const next = { ...old, me: on, count: old.count + (on ? 1 : -1) };
  if (old.names && you) next.names = on ? [...old.names, you] : old.names.filter(name => name !== you);
  if (old.mine !== undefined) next.mine = on;
  return chips.map(chip => chip === old ? next : chip);
}

export class ReactionTaps {
  private taps = new Map<string, Tap>();
  private now: () => number;
  constructor(now: () => number = Date.now) { this.now = now; }

  private key(id: string | number, emoji: string) { return id + ' ' + emoji; }

  /** A message's chips as they should show now. */
  show<C extends TapChip>(id: string | number, chips: C[], you?: string): C[] {
    for (const tap of this.taps.values()) if (tap.id === id) chips = withReaction(chips, tap.emoji, tap.want, you);
    return chips;
  }

  /**
   * Turns your reaction on or off. It shows at once. `chips` are the
   * message's as last read, and `send` flips it at the Market. Gives a
   * promise that fails if the Market refuses (the chip is back as it was by
   * then), or nothing when an earlier tap on it is still going out: that one
   * then sends whatever is still needed.
   */
  tap(id: string | number, emoji: string, chips: TapChip[], send: () => Promise<{ on?: boolean } | null | undefined>): Promise<void> | undefined {
    const key = this.key(id, emoji);
    let tap = this.taps.get(key);
    if (!tap) {
      const on = given(find(chips, emoji));
      this.taps.set(key, tap = { id, emoji, want: on, truth: on, known: false, at: 0 });
    }
    tap.want = !tap.want;
    if (tap.running) return undefined;
    return tap.running = this.run(key, tap, send);
  }

  private async run(key: string, tap: Tap, send: () => Promise<{ on?: boolean } | null | undefined>) {
    try {
      // An answer that isn't what a flip should give means the chat was out
      // of date: flip again, but never for ever.
      for (let odd = 0; tap.want !== tap.truth && odd < 3;) {
        const expected = !tap.truth;
        const answer = await send();
        tap.truth = typeof answer?.on === 'boolean' ? answer.on : expected;
        tap.known = true;
        if (tap.truth !== expected) odd++;
      }
    } catch (error) {
      if (!tap.known) this.taps.delete(key);
      throw error;
    } finally {
      tap.want = tap.truth;
      tap.at = this.now();
      tap.running = undefined;
    }
  }

  /** A read asked for at `asked` is in. Taps it already shows need no
   *  help any more. `chips` gives nothing for a message the read doesn't hold: its taps wait. */
  landed(asked: number, chips: (id: string | number) => TapChip[] | undefined) {
    for (const [key, tap] of this.taps) {
      if (tap.running || asked < tap.at) continue;
      const read = chips(tap.id);
      if (read && (given(find(read, tap.emoji)) === tap.want || asked >= tap.at + TRUST)) this.taps.delete(key);
    }
  }

  /** Once nothing is going out for this reaction, whether it went or not. */
  async idle(id: string | number, emoji: string) {
    await this.taps.get(this.key(id, emoji))?.running?.catch(() => {});
  }

  /** A super reaction took this one's place. */
  forget(id: string | number, emoji: string) { this.taps.delete(this.key(id, emoji)); }
}
