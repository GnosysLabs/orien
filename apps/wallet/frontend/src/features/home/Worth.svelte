<script lang="ts">
  import Dropdown from '../../components/Dropdown.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { currencies, money, moneyName, ornPrice, worthMoney, worthOf, type Fiat } from '../../services/market.ts';
  import { quantity } from '../../services/portfolio.ts';
  import type { ExchangeSession } from '../exchange/session.svelte.ts';

  /** What a balance is worth, in the currency the Exchange shows prices in. It can be changed here too. */
  let { market, unit, balance, dollars }: {
    market: Pick<ExchangeSession, 'money' | 'rates' | 'trades' | 'setMoney'>;
    unit: string; balance: string | null;
    /** The coin's price in dollars, for those the market doesn't price itself. */
    dollars?: number | null;
  } = $props();
  const { t, settings } = display();
  const shown = $derived(worthMoney(market.money, market.rates));
  const worth = $derived(worthOf(unit, quantity(balance), market.money, market.rates, ornPrice(market.trades), dollars));
  const options = $derived(currencies.filter(code => market.rates[code]).map(code => ({
    value: code, label: `${moneyName(code, settings.language)} · ${code.toUpperCase()}`,
  })));
</script>

{#if worth !== null}
  <p>
    <span>≈ {money(worth, shown, settings.language)}</span>
    {#if options.length > 1}
      <Dropdown variant="plain" label={t('Currency')} value={shown} {options} text={shown.toUpperCase()}
        onchange={(code: Fiat) => market.setMoney(code)}/>
    {/if}
  </p>
{/if}

<style>
  p { display: flex; align-items: center; gap: 8px; margin: -4px 0 10px; font-size: 15px; color: var(--dim); font-variant-numeric: tabular-nums; }
  span { min-width: 0; overflow-wrap: anywhere; }
  p :global(.select) { color: var(--dim); }
  p :global(.select:hover) { color: var(--ink); }
  p :global(.select span) { display: inline; }
</style>
