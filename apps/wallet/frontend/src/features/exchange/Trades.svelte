<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { effective, ornText, ownSides, priceIn } from '../../services/market.ts';
  import { ago } from './clock.ts';
  import type { ExchangeSession } from './session.svelte.ts';

  let { session, heading = true }: { session: ExchangeSession; heading?: boolean } = $props();
  const d = display();
  const { t, settings } = d;
  const shownMoney = $derived(effective(session.money, session.rates));
  const sides = $derived(ownSides(session.trades, session.own));
  let busy = $state(false);
  async function older() { busy = true; try { await session.olderTrades(); } finally { busy = false; } }
</script>

<section aria-label={t('Recent trades')}>
  {#if heading}<header><strong>{t('Recent trades')}</strong></header>{/if}
  {#if session.trades.length}
    <div class="head" aria-hidden="true"><span>{t('Price / ORN')}</span><span>{t('Size (ORN)')}</span><span>{t('Time')}</span></div>
    <div class="list">
      {#each session.trades as trade, i (trade.at + ':' + trade.orn + ':' + trade.sol)}
        {@const before = session.trades[i + 1]}
        {@const side = sides[i]}
        <div class="row" class:mine={side} title={side && t(side === 'buy' ? 'You bought' : 'You sold')}>
          <span class="price" class:up={before && trade.price > before.price} class:down={before && trade.price < before.price}>{priceIn(trade.price, shownMoney, session.rates, settings.language)}</span>
          <span class="r">{ornText(trade.orn, settings.language)}</span>
          <span class="when">{ago(trade.at, d)}</span>
        </div>
      {/each}
      {#if session.more}<button class="more action" disabled={busy} onclick={older}>{t('Show more')}</button>{/if}
    </div>
  {:else}
    <p class="none">{t('No swaps completed yet. The next swap sets the price.')}</p>
  {/if}
</section>

<style>
  section { container-type: inline-size; display: flex; flex-direction: column; min-height: 0; height: 100%; font-size: 12.5px; font-variant-numeric: tabular-nums; }
  header { flex: none; padding: 14px var(--gx) 10px; }
  strong { font-size: 13px; font-weight: 520; color: var(--ink); }
  .head, .row { display: grid; grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr) minmax(0, .9fr); gap: 10px; padding-inline: var(--gx); }
  .head { flex: none; padding-block: 7px; border-bottom: 1px solid var(--divider); font-size: 11.5px; color: var(--dim); }
  .head span:nth-child(n+2), .r, .when { text-align: right; }
  .list { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; }
  .row { position: relative; align-items: center; min-height: 29px; border-bottom: 1px solid var(--divider); color: var(--quiet); }
  /* The person's own trades carry a bar at the edge, as their orders do in the order book. */
  .row.mine { background: color-mix(in srgb, var(--accent) 7%, transparent); }
  .row.mine::before { content: ''; position: absolute; inset-block: 0; inset-inline-start: 0; width: 3px; background: var(--accent); }
  .price { font-weight: 480; color: var(--ink); }
  .price.up { color: color-mix(in srgb, var(--good) 78%, var(--dim)); }
  .price.down { color: color-mix(in srgb, var(--danger, #e5675d) 72%, var(--dim)); }
  .when { color: var(--dim); }
  .when { font-size: 12px; }
  .more { display: flex; margin: 16px auto; }
  @container (max-width: 300px) { header, .head, .row { --gx: 18px; } .head, .row { grid-template-columns: minmax(0, 1fr) minmax(0, .9fr) minmax(0, 1.2fr); gap: 6px; } }
  .none { margin: 0; padding: 14px var(--gx); font-size: 12px; color: var(--dim); }
</style>
