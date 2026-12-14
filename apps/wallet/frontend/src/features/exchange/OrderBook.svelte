<script lang="ts">
  import { tick } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { ago } from './clock.ts';
  import { bookRows, bookTotal, bookUnit, effective, ornText, priceIn, spread, type Row, type Side } from '../../services/market.ts';
  import type { ExchangeSession } from './session.svelte.ts';

  // As an exchange shows it: sell orders above, the cheapest nearest the
  // middle, the price between, buy orders below. An order fills the form.
  let { session, pick }: { session: ExchangeSession; pick: (row: Row, side: Side) => void } = $props();
  const d = display();
  const { t, format, settings } = d;
  let asksList = $state<HTMLDivElement>();

  const book = $derived(bookRows(session.book?.offers ?? [], session.sales));
  const shownMoney = $derived(effective(session.money, session.rates));
  const code = $derived(shownMoney === 'sol' ? 'SOL' : shownMoney.toUpperCase());
  const price = (sol: number) => priceIn(sol, shownMoney, session.rates, settings.language);
  const unit = (sol: number) => shownMoney === 'sol' ? bookUnit(sol) : price(sol);
  const total = (sol: number) => shownMoney === 'sol' ? bookTotal(sol) : price(sol);
  const gap = $derived(spread(book));
  const latest = $derived(session.trades[0]);
  const middle = $derived(latest ? price(latest.price) : book.asks[0] ? price(book.asks[0].price) : '—');
  const note = $derived(gap
    ? format('Spread {0}', price(gap.amount)) + ` (${gap.percent.toFixed(1)}%)`
    : latest ? format('Last swap · {0}', ago(latest.at, d)) : t('No trades yet'));
  // The cheapest sell order shows, beside the price.
  $effect(() => { void book; void tick().then(() => { if (asksList) asksList.scrollTop = asksList.scrollHeight; }); });
</script>

<section aria-label={t('Order book')}>
  <div class="cols" aria-hidden="true">
    <span>{format('Price ({0})', code)}</span><span>{t('Amount (ORN)')}</span><span>{format('Total ({0})', code)}</span>
  </div>
  <div class="asks" bind:this={asksList}>
    {#each [...book.asks].reverse() as row (row.id)}
      <button type="button" class="row ask" title={row.name ?? ''} onclick={() => pick(row, 'buy')}>
        <i class={'d-' + row.depth} aria-hidden="true"></i>
        <span class="price">{unit(row.price)}</span><span class="num">{ornText(row.orn, settings.language)} ORN</span><span class="num dim">{total(row.sol)}</span>
      </button>
    {:else}<p class="none">{t('No open sell offers right now')}</p>{/each}
  </div>
  <div class="middle"><b>{middle}</b><span>{note}</span></div>
  <div class="bids">
    {#each book.bids as row (row.id)}
      <button type="button" class="row bid" title={row.name ?? ''} onclick={() => pick(row, 'sell')}>
        <i class={'d-' + row.depth} aria-hidden="true"></i>
        <span class="price">{unit(row.price)}</span><span class="num">{ornText(row.orn, settings.language)} ORN</span><span class="num dim">{total(row.sol)}</span>
      </button>
    {:else}<p class="none">{t('No open buy offers right now')}</p>{/each}
  </div>
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; height: 100%; font-variant-numeric: tabular-nums; }
  .cols, .row { display: grid; grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr) minmax(0, 1fr); gap: 8px; }
  .cols { flex: none; padding: 10px 16px; background: var(--surface); border-bottom: 1px solid var(--divider); font-size: 10.5px; font-weight: 600; letter-spacing: .04em; text-transform: uppercase; color: var(--dim); }
  .cols span:nth-child(n+2), .num { text-align: right; }
  .asks, .bids { display: flex; flex-direction: column; flex: 1 1 0; min-height: 0; overflow-y: auto; overscroll-behavior: contain; }
  .asks > :first-child { margin-top: auto; }
  .asks > *, .bids > * { flex: none; }
  .row { position: relative; overflow: hidden; align-items: center; width: 100%; padding: 8px 16px; text-align: left; color: inherit; font: inherit; border-radius: 0; }
  .row > span { position: relative; z-index: 1; }
  .row:hover { background: var(--selected); }
  i { position: absolute; inset: 0 0 0 auto; z-index: 0; pointer-events: none; }
  .ask i { background: color-mix(in srgb, var(--danger, #e5675d) 11%, transparent); }
  .bid i { background: color-mix(in srgb, var(--good) 11%, transparent); }
  .d-1 { width: 10%; } .d-2 { width: 20%; } .d-3 { width: 30%; } .d-4 { width: 40%; } .d-5 { width: 50%; }
  .d-6 { width: 60%; } .d-7 { width: 70%; } .d-8 { width: 80%; } .d-9 { width: 90%; } .d-10 { width: 100%; }
  .price { font-weight: 600; font-size: 13.5px; }
  .ask .price { color: var(--danger, #e5675d); }
  .bid .price { color: var(--good); }
  .num { font-size: 12.5px; }
  .dim { color: var(--dim); }
  .middle { flex: none; display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; padding: 8px 16px; background: var(--panel); border-block: 1px solid var(--divider); }
  .middle b { font-size: 13px; font-weight: 700; }
  .middle span { font-size: 11.5px; color: var(--dim); }
  .none { margin: 0; padding: 12px 16px; font-size: 12px; text-align: center; color: var(--dim); }
</style>
