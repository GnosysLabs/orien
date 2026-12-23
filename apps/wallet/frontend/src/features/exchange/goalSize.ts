/** Widths as drawn, in the person's language. */
export interface GoalPieces {
  /** The count, the flame with its days, and the prize at its widest. */
  count: number; streak: number; prize: number;
}
export interface GoalSize { /** Whether the flame shows. */ flame: boolean; /** A circle's size; 0 when none fit and a ring stands in. */ dot: number; gap: number }

/** Between the parts of the bar, as its CSS has it. */
export const GAP = 14;
/** Room left free at the ends, so nothing sits against the page's title or the refresh button. */
const AIR = 24;
const dots = [22, 18, 15, 12, 9, 7, 6];
const least = (dot: number) => Math.max(2.4, dot * .42);

/**
 * How the bar fits `width`: the circles shrink first, then the flame hides, and with no
 * room for the smallest circles the ring takes over. Nothing is ever cut short.
 */
export function goalSize(width: number, n: number, { count, streak, prize }: GoalPieces): GoalSize {
  // Lines run only between the circles.
  const lines = n - 1;
  for (const flame of width > 560 ? [true, false] : [false]) {
    const room = width - AIR - (flame ? streak + GAP : 0) - count - GAP - prize - GAP;
    const dot = dots.find(s => n * s + lines * least(s) <= room);
    if (dot) return { flame, dot, gap: Math.min(dot * 1.5, 30, (room - n * dot) / Math.max(1, lines)) };
  }
  return { flame: false, dot: 0, gap: 0 };
}
