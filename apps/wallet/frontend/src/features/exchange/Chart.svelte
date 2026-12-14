<script lang="ts">
  import { onMount } from 'svelte';
  import { CandlestickSeries, createChart, CrosshairMode, HistogramSeries, LineStyle, type IChartApi, type ISeriesApi, type UTCTimestamp } from 'lightweight-charts';
  import { display } from '../../preferences.svelte.ts';
  import { candles, change, chartRange, effective, localTime, priceIn, type Frame } from '../../services/market.ts';
  import type { ExchangeSession } from './session.svelte.ts';

  // Drawn by TradingView's Lightweight Charts (Apache 2.0), in the theme's
  // colours: candles and volume, the price scale on the right, a crosshair
  // with its price and time, dragging and zooming through history. Prices
  // are in the Exchange's money at today's SOL rate, as the book shows them.
  let { session }: { session: ExchangeSession } = $props();
  const { t, settings } = display();
  let canvas = $state<HTMLDivElement>();
  let chart: IChartApi | undefined;
  let candleSeries: ISeriesApi<'Candlestick'> | undefined;
  let volumeSeries: ISeriesApi<'Histogram'> | undefined;
  let key = '';
  let pointed = $state<number>();

  const list = $derived(candles(session.trades, session.frame));
  const shownMoney = $derived(effective(session.money, session.rates));
  const price = (sol: number) => priceIn(sol, shownMoney, session.rates, settings.language);
  const last = $derived(list[list.length - 1]);
  const move = $derived(change(list));
  const hour12 = !!new Intl.DateTimeFormat(undefined, { hour: 'numeric' }).resolvedOptions().hour12;
  const frameNames: Frame[] = ['1h', '4h', '1d'];
  const label = (frame: Frame) => frame.toUpperCase();

  const colors = () => {
    const css = getComputedStyle(canvas!);
    const read = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
    return { good: read('--good', '#5fd3a1'), bad: read('--danger', '#e5675d'), dim: read('--dim', '#96a1ba'), line: read('--divider', '#2e3852'), tag: read('--selected', '#1d1d20'), ink: read('--ink', '#f3f3f5') };
  };
  const mix = (a: string, b: string, share: number) => {
    const pa = /^#([0-9a-f]{6})$/i.exec(a), pb = /^#([0-9a-f]{6})$/i.exec(b);
    if (!pa || !pb) return a;
    const x = parseInt(pa[1]!, 16), y = parseInt(pb[1]!, 16);
    const ch = (shift: number) => Math.round(((x >> shift) & 255) * (1 - share) + ((y >> shift) & 255) * share);
    return '#' + [16, 8, 0].map(sh => ch(sh).toString(16).padStart(2, '0')).join('');
  };
  const alpha = (color: string, a: number) => {
    const m = /^#([0-9a-f]{6})$/i.exec(color);
    if (!m) return color;
    const n = parseInt(m[1]!, 16);
    return `rgba(${n >> 16}, ${(n >> 8) & 255}, ${n & 255}, ${a})`;
  };
  const when = (time: number) => new Date(time * 1000).toLocaleString(settings.language, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit', timeZone: 'UTC' });
  const tick = (time: number, kind: number) => {
    const at = new Date(time * 1000);
    if (kind === 2) return at.toLocaleDateString(settings.language, { month: 'short', day: 'numeric', timeZone: 'UTC' });
    if (kind !== 3) return null;
    if (!hour12) return at.toLocaleTimeString(settings.language, { hour: '2-digit', minute: '2-digit', hour12: false, timeZone: 'UTC' });
    return at.toLocaleTimeString(settings.language, at.getUTCMinutes() ? { hour: 'numeric', minute: '2-digit', timeZone: 'UTC' } : { hour: 'numeric', timeZone: 'UTC' });
  };

  let fitting = false;
  // All the candles, with a little room before the first so its date shows.
  function fit() {
    if (list.length) chart?.timeScale().setVisibleLogicalRange({ from: -1.5, to: list.length + 2 });
  }
  function build() {
    if (!canvas || chart) return;
    const col = colors();
    chart = createChart(canvas, {
      autoSize: true,
      layout: { background: { color: 'transparent' }, textColor: col.dim, fontSize: 11, fontFamily: getComputedStyle(canvas).fontFamily, attributionLogo: true },
      grid: { vertLines: { visible: false }, horzLines: { color: col.line } },
      rightPriceScale: { borderVisible: false, scaleMargins: { top: 0.1, bottom: 0.22 } },
      localization: { timeFormatter: when },
      timeScale: { borderVisible: false, timeVisible: true, secondsVisible: false, rightOffset: 3, minBarSpacing: 3, tickMarkFormatter: tick },
      crosshair: { mode: CrosshairMode.Normal, vertLine: { style: LineStyle.Dashed, width: 1 }, horzLine: { style: LineStyle.Dashed, width: 1 } },
      handleScale: { axisPressedMouseMove: false },
    });
    candleSeries = chart.addSeries(CandlestickSeries, {
      borderVisible: false,
      priceFormat: { type: 'custom', minMove: 1e-9, formatter: (p: number) => price(p) },
      autoscaleInfoProvider: () => {
        const range = chartRange(list);
        return range ? { priceRange: { minValue: range.min, maxValue: range.max } } : null;
      },
    });
    volumeSeries = chart.addSeries(HistogramSeries, { priceScaleId: 'vol', priceFormat: { type: 'volume' }, lastValueVisible: false, priceLineVisible: false });
    chart.priceScale('vol').applyOptions({ scaleMargins: { top: 0.8, bottom: 0 } });
    // The window settles after the chart is drawn: keep it fitted until the person drags or zooms.
    chart.timeScale().subscribeSizeChange(() => { if (fitting) fit(); });
    canvas.addEventListener('pointerdown', () => fitting = false);
    canvas.addEventListener('wheel', () => fitting = false, { passive: true });
    // Pointing at a candle: its price beside the pair.
    chart.subscribeCrosshairMove(param => {
      const c = candleSeries && param.seriesData ? param.seriesData.get(candleSeries) : undefined;
      pointed = c && 'close' in c ? Number(c.close) : undefined;
    });
  }

  function paint() {
    if (!chart || !candleSeries || !volumeSeries) return;
    const col = colors();
    chart.applyOptions({
      layout: { textColor: col.dim }, grid: { horzLines: { color: alpha(col.line, 0.55) } },
      crosshair: {
        vertLine: { color: alpha(col.dim, 0.55), labelBackgroundColor: col.tag },
        horzLine: { color: alpha(col.dim, 0.55), labelBackgroundColor: col.tag },
      },
    });
    candleSeries.applyOptions({
      upColor: mix(col.good, col.dim, 0.18), downColor: mix(col.bad, col.dim, 0.35), wickUpColor: mix(col.good, col.dim, 0.18), wickDownColor: mix(col.bad, col.dim, 0.35),
      priceFormat: { type: 'custom', minMove: 1e-9, formatter: (p: number) => price(p) },
    });
    const end = list[list.length - 1];
    const next = JSON.stringify([session.frame, list.length, end?.t, end?.c, shownMoney, session.rates[shownMoney === 'sol' ? 'usd' : shownMoney]]);
    if (next === key) return;
    const fresh = !key || JSON.parse(key)[0] !== session.frame;
    key = next;
    const offset = new Date().getTimezoneOffset();
    candleSeries.setData(list.map(c => ({ time: localTime(c.t, offset) as UTCTimestamp, open: c.o, high: c.h, low: c.l, close: c.c })));
    volumeSeries.setData(list.map(c => ({ time: localTime(c.t, offset) as UTCTimestamp, value: c.v, color: alpha(col.dim, 0.3) })));
    if (fresh) { fitting = true; fit(); }
  }

  onMount(() => {
    build();
    // A new theme recolours the chart.
    const root = canvas?.closest('[data-theme]');
    const watch = root ? new MutationObserver(() => { key = ''; paint(); }) : undefined;
    if (root) watch?.observe(root, { attributes: true, attributeFilter: ['data-theme'] });
    return () => { watch?.disconnect(); chart?.remove(); chart = candleSeries = volumeSeries = undefined; };
  });
  $effect(() => { void list; void shownMoney; void session.rates; void settings.language; paint(); });
</script>

<section aria-label={t('ORN / SOL price chart')}>
  <header>
    <strong>ORN / SOL</strong>
    {#if last}
      <b>{price(pointed ?? last.c)}</b>
      <span class:up={move > 0} class:down={move < 0}>{move >= 0 ? '+' : ''}{move.toFixed(2)}%</span>
    {/if}
    <div class="frames" role="group" aria-label={t('Candle length')}>
      {#each frameNames as frame}
        <button type="button" aria-pressed={session.frame === frame} onclick={() => session.setFrame(frame)}>{label(frame)}</button>
      {/each}
    </div>
  </header>
  <div class="body">
    <div class="canvas" bind:this={canvas} hidden={!list.length}></div>
    {#if !list.length}<p class="empty">{t('The chart begins as soon as the first ORN / SOL swap completes.')}</p>{/if}
  </div>
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; height: 100%; font-variant-numeric: tabular-nums; }
  header { display: flex; align-items: baseline; gap: 9px; padding: 14px var(--gx) 0; flex: none; font-size: 12px; color: var(--dim); }
  strong { color: var(--ink); font-size: 13px; font-weight: 520; }
  b { color: var(--quiet); font-weight: 500; }
  .up { color: var(--good); }
  .down { color: var(--danger, #e5675d); }
  .frames { margin-left: auto; display: flex; gap: 14px; }
  .frames button { font-size: 12px; font-weight: 490; color: var(--dim); }
  .frames button:hover, .frames button[aria-pressed=true] { color: var(--ink); }
  .frames button[aria-pressed=true] { font-weight: 560; }
  .body { flex: 1; min-height: 0; position: relative; display: flex; flex-direction: column; padding: 4px 0 0 var(--gx); }
  .canvas { flex: 1; min-height: 0; position: relative; align-self: stretch; }
  .canvas[hidden] { display: none; }
  .empty { margin: auto; padding: 20px 24px; text-align: center; color: var(--dim); font-size: 12.5px; line-height: 1.5; }
  /* TradingView's logo on the chart. Its library adds these rules itself in
     a way the wallet's content policy doesn't allow, which left the logo unplaced. */
  :global(a#tv-attr-logo) { --fill: #131722; --stroke: #fff; position: absolute; left: 10px; bottom: 28px; height: 19px; width: 35px; margin: 0; padding: 0; border: 0; z-index: 3; opacity: .55; }
  :global(a#tv-attr-logo[data-dark]) { --fill: #D1D4DC; --stroke: #131722; }
</style>
