<script lang="ts">
  import { onMount } from 'svelte';
  import { CandlestickSeries, createChart, CrosshairMode, HistogramSeries, type IChartApi, type ISeriesApi, type UTCTimestamp } from 'lightweight-charts';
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
    return { good: read('--good', '#5fd3a1'), bad: read('--danger', '#e5675d'), dim: read('--dim', '#96a1ba'), line: read('--divider', '#2e3852') };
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
  function build() {
    if (!canvas || chart) return;
    const col = colors();
    chart = createChart(canvas, {
      autoSize: true,
      layout: { background: { color: 'transparent' }, textColor: col.dim, fontSize: 11, fontFamily: getComputedStyle(canvas).fontFamily, attributionLogo: true },
      grid: { vertLines: { visible: false }, horzLines: { color: col.line } },
      rightPriceScale: { borderVisible: false, scaleMargins: { top: 0.12, bottom: 0.24 } },
      localization: { timeFormatter: when },
      timeScale: { borderVisible: false, timeVisible: true, secondsVisible: false, rightOffset: 3, minBarSpacing: 3, tickMarkFormatter: tick },
      crosshair: { mode: CrosshairMode.Normal },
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
    chart.timeScale().subscribeSizeChange(() => { if (fitting) chart?.timeScale().fitContent(); });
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
      layout: { textColor: col.dim }, grid: { horzLines: { color: col.line } },
      crosshair: { vertLine: { color: col.dim, labelBackgroundColor: col.line }, horzLine: { color: col.dim, labelBackgroundColor: col.line } },
    });
    candleSeries.applyOptions({
      upColor: col.good, downColor: col.bad, wickUpColor: col.good, wickDownColor: col.bad,
      priceFormat: { type: 'custom', minMove: 1e-9, formatter: (p: number) => price(p) },
    });
    const end = list[list.length - 1];
    const next = JSON.stringify([session.frame, list.length, end?.t, end?.c, shownMoney, session.rates[shownMoney === 'sol' ? 'usd' : shownMoney]]);
    if (next === key) return;
    const fresh = !key || JSON.parse(key)[0] !== session.frame;
    key = next;
    const offset = new Date().getTimezoneOffset();
    candleSeries.setData(list.map(c => ({ time: localTime(c.t, offset) as UTCTimestamp, open: c.o, high: c.h, low: c.l, close: c.c })));
    volumeSeries.setData(list.map(c => ({ time: localTime(c.t, offset) as UTCTimestamp, value: c.v, color: alpha(c.c >= c.o ? col.good : col.bad, 0.35) })));
    if (fresh) { fitting = true; chart.timeScale().fitContent(); }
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
    <div class="pair"><h3>ORN / SOL</h3>
      {#if last}
        <b>{price(pointed ?? last.c)}</b>
        <span class:up={move > 0} class:down={move < 0}>{move >= 0 ? '+' : ''}{move.toFixed(2)}%</span>
      {/if}
    </div>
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
  section { display: flex; flex-direction: column; min-height: 0; height: 100%; }
  header { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 0 16px; min-height: 46px; flex: none; }
  .pair { display: flex; align-items: baseline; gap: 10px; min-width: 0; overflow: hidden; white-space: nowrap; }
  h3 { margin: 0; font-size: 13px; font-weight: 580; letter-spacing: 0; }
  b { font-size: 14px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .pair span { font-size: 12px; font-weight: 560; font-variant-numeric: tabular-nums; color: var(--dim); }
  .up { color: var(--good) !important; }
  .down { color: var(--danger, #e5675d) !important; }
  .frames { display: flex; gap: 2px; padding: 2px; border: 1px solid var(--divider); border-radius: 9px; background: var(--panel); }
  .frames button { min-width: 36px; height: 26px; padding: 0 9px; border-radius: 7px; font-size: 11.5px; font-weight: 600; color: var(--dim); }
  .frames button:hover { color: var(--ink); }
  .frames button[aria-pressed=true] { background: var(--selected); color: var(--ink); }
  .body { flex: 1; min-height: 0; position: relative; display: flex; flex-direction: column; }
  .canvas { flex: 1; min-height: 0; position: relative; align-self: stretch; }
  .canvas[hidden] { display: none; }
  .empty { margin: auto; padding: 20px 24px; text-align: center; color: var(--dim); font-size: 12.5px; line-height: 1.5; }
  /* TradingView's logo on the chart. Its library adds these rules itself in
     a way the wallet's content policy doesn't allow, which left the logo unplaced. */
  :global(a#tv-attr-logo) { --fill: #131722; --stroke: #fff; position: absolute; left: 10px; bottom: 10px; height: 19px; width: 35px; margin: 0; padding: 0; border: 0; z-index: 3; }
  :global(a#tv-attr-logo[data-dark]) { --fill: #D1D4DC; --stroke: #131722; }
</style>
