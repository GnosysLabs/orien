/** Widths as drawn, in the person's language. */
export interface GoalPieces {
  /** "Trades today", the count, the flame with its days, and the prize at its widest. */
  name: number; count: number; streak: number; prize: number;
}
export interface GoalSize { words: boolean; /** A circle's size; 0 when none fit and a ring stands in. */ dot: number; gap: number }

/** Between the parts of the bar, as its CSS has it. */
export const GAP = 14;
/** Room left free at the ends, so nothing sits against the page's title or the refresh button. */
const AIR = 24;
const dots = [22, 18, 15, 12, 9, 7, 6];
const least = (dot: number) => Math.max(2.4, dot * .42);

/**
 * How the bar fits `width`: the circles shrink first, then the words hide, and with no
 * room for the smallest circles the ring takes over. Nothing is ever cut short.
 */
export function goalSize(width: number, n: number, { name, count, streak, prize }: GoalPieces): GoalSize {
  for (const words of width > 560 ? [true, false] : [false]) {
    const room = width - AIR - (words ? streak + GAP + name + 9 : 0) - count - GAP - prize - GAP;
    const dot = dots.find(s => n * (s + least(s)) <= room);
    if (dot) return { words, dot, gap: Math.min(dot * 1.5, 30, (room - n * dot) / n) };
  }
  return { words: false, dot: 0, gap: 0 };
}
