import { type BarPrice, CandlestickSeries, createChart, HistogramSeries, type ISeriesApi, type UTCTimestamp } from 'lightweight-charts';
import { chartRange, type Candle } from '../../services/market.ts';
import { chartPicture } from './chartPicture.ts';
import { alpha, candleColors, priceFormat, tickText, type Palette } from './chartLook.ts';

// The picture of the price chart people share: the candles they were looking at, redrawn at
// one size (16:9) however small their chart is, with the price and the 24 hours' change over
// them. It holds only what everyone can see on the Exchange, never the person's own orders or
// balance. Its times are UTC, since people everywhere read it, and so it doesn't tell where
// the person is.

// Its words are large because a chat shows it at less than a third of its size.
const { width: WIDTH, height: HEIGHT } = chartPicture;
const EDGE = 56, TOP = 236, BOTTOM = 12, LABELS = 34;

export type Shot = {
  list: readonly Candle[];
  /** The candles in view, as the chart counts them, and the prices if the person set those too. */
  view: { from: number; to: number } | null; prices: { from: number; to: number } | null;
  /** The candle length, as its button says it. */
  frame: string;
  /** The latest price, with its currency. */
  price: string;
  /** Over 24 hours, in percent. */
  change: number | null;
  /** A price on the scale. */
  scale: (sol: number) => string;
  colors: Palette; font: string; language: string; hour12: boolean; at: Date;
};

const frames = (n: number) => new Promise<void>(done => {
  const next = () => n-- > 0 ? requestAnimationFrame(next) : done();
  next();
});

/** Orien's mark (ui/mark.svg), `size` wide. */
function mark(g: CanvasRenderingContext2D, x: number, y: number, size: number) {
  g.save();
  g.translate(x, y);
  g.scale(size / 360, size / 360);
  g.translate(-76, -74);
  const bar = (x: number, y: number, w: number, h: number, r: number) => { g.beginPath(); g.roundRect(x, y, w, h, r); g.fill(); };
  for (const turn of [0, -44, 44]) {
    g.save();
    g.translate(256, 298);
    g.rotate(turn * Math.PI / 180);
    g.translate(-256, -298);
    bar(239, 74, 36, 66, 18);
    g.restore();
  }
  g.beginPath();
  g.arc(256, 298, 118, Math.PI, 0);
  g.fill();
  bar(76, 338, 360, 40, 20);
  bar(156, 406, 200, 36, 18);
  g.restore();
}

/** Draws the picture, as a JPEG data URL. */
export async function snapshot(shot: Shot): Promise<string> {
  const { colors, list } = shot;
  const stage = document.createElement('div');
  Object.assign(stage.style, { position: 'fixed', left: '-9999px', top: '0', width: WIDTH + 'px', height: HEIGHT - TOP - BOTTOM + 'px', pointerEvents: 'none' });
  stage.inert = true;
  document.body.append(stage);
  const chart = createChart(stage, {
    width: WIDTH, height: HEIGHT - TOP - BOTTOM,
    layout: { background: { color: 'transparent' }, textColor: colors.dim, fontSize: LABELS, fontFamily: shot.font, attributionLogo: false },
    grid: { vertLines: { visible: false }, horzLines: { color: alpha(colors.line, 0.55) } },
    rightPriceScale: { borderVisible: false, scaleMargins: { top: 0.1, bottom: 0.22 } },
    timeScale: { borderVisible: false, timeVisible: true, secondsVisible: false, minBarSpacing: 1,
      tickMarkFormatter: (time: number, kind: number) => tickText(time, kind, list, 0, shot.language, shot.hour12) },
  });
  try {
    const labels = priceFormat(shot.scale, () => candles, LABELS);
    let written: string[] = [];
    const candles: ISeriesApi<'Candlestick'> = chart.addSeries(CandlestickSeries, {
      borderVisible: false, ...candleColors(colors), priceLineWidth: 2,
      priceFormat: { ...labels, tickmarksFormatter: (prices: BarPrice[]) => written = labels.tickmarksFormatter!(prices) },
      autoscaleInfoProvider: () => {
        const range = chartRange(list);
        return range ? { priceRange: { minValue: range.min, maxValue: range.max } } : null;
      },
    });
    const volume = chart.addSeries(HistogramSeries, { priceScaleId: 'vol', priceFormat: { type: 'volume' }, lastValueVisible: false, priceLineVisible: false });
    chart.priceScale('vol').applyOptions({ scaleMargins: { top: 0.8, bottom: 0 } });
    candles.setData(list.map(c => ({ time: c.t as UTCTimestamp, open: c.o, high: c.h, low: c.l, close: c.c })));
    volume.setData(list.map(c => ({ time: c.t as UTCTimestamp, value: c.v, color: alpha(colors.dim, 0.3) })));
    const show = () => chart.timeScale().setVisibleLogicalRange(shot.view ?? { from: -0.5, to: list.length + 2 });
    show();
    if (shot.prices) chart.priceScale('right').setVisibleRange(shot.prices);
    // The chart sizes its canvases once the page has laid them out.
    await frames(2);
    // It makes room for its first and last price only: one between them can be wider.
    const ruler = document.createElement('canvas').getContext('2d');
    if (!ruler) throw 'unavailable';
    ruler.font = `${LABELS}px ${shot.font}`;
    chart.priceScale('right').applyOptions({ minimumWidth: Math.ceil(Math.max(0, ...written.map(words => ruler.measureText(words).width)) + LABELS * 1.2) });
    show();
    // The labels again, now that the candles in view are settled and the tag with them.
    candles.applyOptions({ priceFormat: candles.options().priceFormat });
    await frames(2);

    const canvas = document.createElement('canvas');
    canvas.width = WIDTH;
    canvas.height = HEIGHT;
    const g = canvas.getContext('2d');
    if (!g) throw 'unavailable';
    g.fillStyle = colors.ground;
    g.fillRect(0, 0, WIDTH, HEIGHT);
    g.drawImage(chart.takeScreenshot(), 0, TOP, WIDTH, HEIGHT - TOP - BOTTOM);

    const text = (words: string, x: number, y: number, size: number, weight: number, color: string, spacing = 0) => {
      g.font = `${weight} ${size}px ${shot.font}`;
      g.letterSpacing = spacing + 'px';
      g.fillStyle = color;
      g.fillText(words, x, y);
      return g.measureText(words).width;
    };
    g.textBaseline = 'alphabetic';
    let x = EDGE + text('ORN/SOL', EDGE, 84, 46, 600, colors.ink, -0.9) + 20;
    text(shot.frame, x, 84, 38, 500, colors.dim);
    x = EDGE + text(shot.price, EDGE, 180, 84, 600, colors.ink, -2.6) + 28;
    if (shot.change !== null) {
      const color = shot.change > 0 ? colors.good : shot.change < 0 ? colors.bad : colors.dim;
      x += text((shot.change > 0 ? '+' : '') + shot.change.toFixed(2) + '%', x, 180, 46, 560, color, -0.8) + 14;
      text('24h', x, 180, 38, 480, colors.dim);
    }
    // Where it is from, and when.
    g.textAlign = 'right';
    const from = text('Orien Exchange', WIDTH - EDGE, 84, 42, 600, colors.ink, -0.7);
    text(shot.at.toLocaleString(shot.language, { year: 'numeric', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit',
      hour12: shot.hour12, timeZone: 'UTC' }) + ' UTC', WIDTH - EDGE, 138, 34, 450, colors.dim);
    g.fillStyle = colors.ink;
    mark(g, WIDTH - EDGE - from - 66, 46, 48);
    return canvas.toDataURL('image/jpeg', 0.94);
  } finally {
    chart.remove();
    stage.remove();
  }
}
