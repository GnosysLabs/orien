import type { ISeriesApi, PriceFormatCustom } from 'lightweight-charts';
import type { Candle } from '../../services/market.ts';
import { localTime } from '../../services/market.ts';

// How the price chart looks, for the chart itself (Chart.svelte) and the picture of it people share (snapshot.ts).

export type Palette = { good: string; bad: string; dim: string; line: string; tag: string; ink: string; ground: string };
/** The theme's colours, read where the chart stands. */
export function palette(node: Element): Palette {
  const css = getComputedStyle(node);
  const read = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
  return { good: read('--good', '#5fd3a1'), bad: read('--danger', '#e5675d'), dim: read('--dim', '#96a1ba'), line: read('--divider', '#2e3852'),
    tag: read('--selected', '#1d1d20'), ink: read('--ink', '#f3f3f5'), ground: read('--background', '#0a0a0c') };
}
export const mix = (a: string, b: string, share: number) => {
  const pa = /^#([0-9a-f]{6})$/i.exec(a), pb = /^#([0-9a-f]{6})$/i.exec(b);
  if (!pa || !pb) return a;
  const x = parseInt(pa[1]!, 16), y = parseInt(pb[1]!, 16);
  const ch = (shift: number) => Math.round(((x >> shift) & 255) * (1 - share) + ((y >> shift) & 255) * share);
  return '#' + [16, 8, 0].map(sh => ch(sh).toString(16).padStart(2, '0')).join('');
};
export const alpha = (color: string, a: number) => {
  const m = /^#([0-9a-f]{6})$/i.exec(color);
  if (!m) return color;
  const n = parseInt(m[1]!, 16);
  return `rgba(${n >> 16}, ${(n >> 8) & 255}, ${n & 255}, ${a})`;
};
/** The candles' colours, softened towards the theme's grey. */
export function candleColors(col: Palette) {
  const up = mix(col.good, col.dim, 0.18), down = mix(col.bad, col.dim, 0.35);
  return { upColor: up, downColor: down, wickUpColor: up, wickDownColor: down };
}

/** The price scale's labels, in letters `size` high. The one the current price's tag would cover is left out. */
export function priceFormat(text: (sol: number) => string, series: () => ISeriesApi<'Candlestick'> | undefined, size: number): PriceFormatCustom {
  // The chart counts its labels down in steps, which can end a hair away from 0.
  const formatter = (p: number) => Math.abs(p) < 1e-12 ? text(0) : p < 0 ? '' : text(p);
  return {
    type: 'custom', minMove: 1e-9, formatter,
    tickmarksFormatter: prices => {
      const shown = series(), last = shown?.lastValueData(false);
      const tag = shown && last && !last.noData ? shown.priceToCoordinate(last.price) : null;
      return prices.map(p => {
        const at = tag === null ? null : shown!.priceToCoordinate(p);
        return at !== null && Math.abs(at - tag!) < size * 1.2 ? '' : formatter(p);
      });
    },
  };
}

/** The time scale's labels, for candles shifted by `offset` minutes from UTC. A label over
 *  the first candles would be cut by the edge, so it is left out. */
export function tickText(time: number, kind: number, list: readonly Candle[], offset: number, language: string, hour12: boolean): string | null {
  if (list[2] && time <= localTime(list[2].t, offset)) return '';
  const at = new Date(time * 1000);
  if (kind === 2) return at.toLocaleDateString(language, { month: 'short', day: 'numeric', timeZone: 'UTC' });
  if (kind !== 3) return null;
  if (!hour12) return at.toLocaleTimeString(language, { hour: '2-digit', minute: '2-digit', hour12: false, timeZone: 'UTC' });
  return at.toLocaleTimeString(language, at.getUTCMinutes() ? { hour: 'numeric', minute: '2-digit', timeZone: 'UTC' } : { hour: 'numeric', timeZone: 'UTC' });
}
