<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { bookTotal, effective, ornText, priceIn } from '../../services/market.ts';
  import { ago } from './clock.ts';
  import type { ExchangeSession } from './session.svelte.ts';

  let { session, heading = true }: { session: ExchangeSession; heading?: boolean } = $props();
  const d = display();
  const { t, settings } = d;
  const shownMoney = $derived(effective(session.money, session.rates));
  let busy = $state(false);
  async function older() { busy = true; try { await session.olderTrades(); } finally { busy = false; } }
</script>

<section aria-label={t('Recent trades')}>
  {#if heading}<h3>{t('Recent trades')}</h3>{/if}
  {#if session.trades.length}
    <div class="head" aria-hidden="true"><span>{t('Price / ORN')}</span><span>{t('Amount')}</span><span>{t('Total')}</span><span>{t('Time')}</span></div>
    <div class="list">
      {#each session.trades as trade (trade.at + ':' + trade.orn + ':' + trade.sol)}
        <div class="row">
          <span>{priceIn(trade.price, shownMoney, session.rates, settings.language)}</span>
          <span class="r">{ornText(trade.orn, settings.language)} ORN</span>
          <span class="r dim">{bookTotal(trade.sol)} SOL</span>
          <span class="when">{ago(trade.at, d)}</span>
        </div>
      {/each}
      {#if session.more}<button class="more" disabled={busy} onclick={older}>{t('Show more')}</button>{/if}
    </div>
  {:else}
    <p class="none">{t('No swaps completed yet. The next swap sets the price.')}</p>
  {/if}
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; height: 100%; font-variant-numeric: tabular-nums; }
  h3 { flex: none; margin: 0; padding: 14px 16px 12px; font-size: 13px; font-weight: 580; }
  .head, .row { display: grid; grid-template-columns: 1.2fr .9fr .9fr auto; gap: 10px; padding-inline: 16px; }
  .head { flex: none; padding-block: 9px; background: var(--panel); border-block: 1px solid var(--divider); font-size: 10.5px; font-weight: 600; letter-spacing: .04em; text-transform: uppercase; color: var(--dim); }
  .head span:nth-child(n+2), .r { text-align: right; }
  .list { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; }
  .row { align-items: center; padding-block: 11px; border-top: 1px solid color-mix(in srgb, var(--divider) 65%, transparent); font-size: 13px; }
  .row:first-child { border-top: 0; }
  .dim { color: var(--dim); }
  .when { min-width: 62px; text-align: right; font-size: 11.5px; color: var(--dim); }
  .more { display: block; margin: 10px auto 14px; font-size: 12px; color: var(--dim); }
  .more:hover { color: var(--ink); }
  .none { margin: 0; padding: 24px 16px; text-align: center; color: var(--dim); font-size: 12.5px; line-height: 1.5; }
</style>
