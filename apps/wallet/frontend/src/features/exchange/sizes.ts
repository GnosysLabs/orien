// The lines between the Exchange's panels can be dragged, but for the one under the form, which
// always shows in full. Each keeps the share of the page its
// panel takes, so the sizes suit a larger or smaller window. A line never moved has none, and
// the page's own layout decides.

/** A line, named after the panel it sizes: the form's column, the order book, the orders' list. */
export type Line = 'side' | 'book' | 'orders';
export type Sizes = Partial<Record<Line, number>>;
export const lines: readonly Line[] = ['side', 'book', 'orders'];

/** The least each panel can be, in pixels: everything in it still fits. */
const least: Record<Line, number> = { side: 268, book: 246, orders: 122 };
/** What stays for the panels across the line, in pixels. */
const chart = 280;
const beside: Record<Line, number> = { side: chart + least.book, book: chart, orders: 232 };

/** Sizes kept on this device; anything damaged is left out. */
export function readSizes(text: string | null): Sizes {
  const sizes: Sizes = {};
  try {
    const kept = JSON.parse(text ?? 'null') as Record<string, unknown> | null;
    for (const line of lines) {
      const share = kept?.[line];
      if (typeof share === 'number' && share > 0 && share < 1) sizes[line] = share;
    }
  } catch { /* the usual sizes */ }
  return sizes;
}

/** The panel's size as CSS. The browser keeps it within its limits in any window. The order book's
 *  share is of the whole page, so widening the form's column takes from the chart. */
export const track = (line: Line, share: number) =>
  `clamp(${least[line]}px, ${+(share * 100).toFixed(3)}${line === 'book' ? 'cqw' : '%'}, calc(100% - ${beside[line]}px))`;

/** The panel's share once its line is dragged to `size` pixels, in a row or column `room` pixels long. */
export function shareAt(line: Line, size: number, room: number, page: number) {
  const within = Math.max(least[line], Math.min(size, room - beside[line]));
  return Math.min(.99, within / page);
}
