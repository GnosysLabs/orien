<script lang="ts">
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { briefAmount } from '../../services/amount.ts';
  import { groupHoldings, key, quantity, type Holding } from '../../services/portfolio.ts';

  let { rows, prices, cash, loading, editing, hidden, choose }: {
    rows: Holding[]; prices: Record<string, number | null>; cash: Intl.NumberFormat;
    loading: boolean; editing: boolean; hidden: string[]; choose: (row: Holding) => void;
  } = $props();
  const { t, format, settings } = display();
  const groups = $derived(groupHoldings(rows));
  const stablecoins = $derived(['USDC', 'USDT'].filter(unit => rows.some(row => row.unit === unit)));
  const colors: Record<string, string> = {
    SOL: '#704acb', bitcoin: '#ed9225', ethereum: '#627eea', 'binance-smart-chain': '#a57b00',
    base: '#305eee', 'arbitrum-one': '#3475b5', polygon: '#8141cc', avalanche: '#cf4049', optimism: '#e42235',
  };
</script>

<div class="holdings">
  <table aria-label={t('Portfolio')}>
    <thead>
      <tr>
        <th scope="col">{t('Network')}</th>
        <th scope="col">Native asset</th>
        {#each stablecoins as unit}
          <th scope="col"><span class="heading"><Mark unit={unit === 'USDC' ? 'USDC' : 'usdt'} size={16}/>{unit}</span></th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each groups as group (group.id)}
        <tr>
          <th scope="row">
            <span class="name">
              <span class="coin" style:background={colors[group.logo] ?? 'var(--stroke)'} class:orien-coin={group.unit === 'ORN'}>
                <Mark unit={group.logo} size={19}/>
              </span>
              {group.name}
            </span>
          </th>
          {#each [group.unit, ...stablecoins] as unit (unit)}
            {@const row = group.assets.find(asset => asset.unit === unit)}
            <td class:missing={!row}>
              {#if row}
                {@const amount = quantity(row.balance)}
                {@const price = prices[unit]}
                {@const visibility = unit === 'ORN' ? 'Pinned' : hidden.includes(key(row)) ? 'Hidden' : 'Visible'}
                {@const balance = settings.hidden ? '••••' : row.balance ?? (loading ? '…' : t('Not available'))}
                <button class="position" class:zero={!editing && amount === 0}
                  disabled={editing && unit === 'ORN'} title={group.name + ' · ' + unit}
                  aria-label={group.name + ' · ' + unit + ' · ' + (editing ? visibility : balance)}
                  onclick={() => choose(row)}>
                  <span class="mobile-unit">{unit}</span>
                  <span class="figure">
                    {editing ? visibility : balance}{#if unit === group.unit}<span class="native-unit">{unit}</span>{/if}
                    {#if !editing && amount !== null && amount > 0 && price}<small>{cash.format(amount * price)}</small>{/if}
                    {#if !editing && !settings.hidden && row.inOrders}<small>{format('{0} ORN in sell orders', briefAmount(row.inOrders))}</small>{/if}
                  </span>
                </button>
              {:else}
                <span aria-hidden="true">—</span>
              {/if}
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .holdings { min-width: 0; }
  table { table-layout: fixed; width: 100%; border-spacing: 0; text-align: right; font-size: 13px; }
  th, td { padding: 0; border-bottom: 1px solid var(--stroke); }
  th:first-child { text-align: left; }
  thead th { color: var(--dim);
    font-weight: 500; font-size: 12px; padding: 0 8px 10px; }
  .name, .heading { display: flex; align-items: center; gap: 9px; }
  .heading { justify-content: flex-end; gap: 5px; }
  .name { font-weight: 540; padding: 6px 0 6px 6px; }
  .coin { display: grid; place-items: center; width: 30px; height: 30px; flex: none; border-radius: 50%; color: white; }
  .orien-coin { color: var(--ink); }
  .position { display: flex; justify-content: flex-end; align-items: center; width: 100%; min-height: 46px; padding: 4px 8px;
    text-align: right; font-weight: 550; font-variant-numeric: tabular-nums; border-radius: 7px; }
  .position:hover, .position:focus-visible { background: var(--surface-hover); color: var(--ink); }
  .position:focus-visible { box-shadow: inset 0 0 0 1px var(--accent); }
  .figure { min-width: 0; overflow-wrap: anywhere; }
  .mobile-unit { display: none; }
  .native-unit { margin-inline-start: 5px; font-size: 12px; }
  .native-unit, .zero, small { color: var(--dim); font-weight: 450; }
  small { display: block; font-size: 12px; }
  .missing { color: var(--dim); opacity: .5; padding-right: 8px; }
  @media (min-width: 680px) {
    .holdings { grid-column: 2; grid-row: 1 / 3; border-left: 1px solid var(--stroke); padding-left: 18px;
      max-height: clamp(200px, 100dvh - 182px, 510px); overflow-y: auto; overscroll-behavior: contain; }
  }
  @media (min-width: 940px) {
    /* Only rows scroll. The header and body use the same fixed column widths
       but have disjoint paint areas, even at fractional window sizes. */
    .holdings { overflow: hidden; }
    th:first-child, th:nth-child(2), td:nth-child(2) { width: 29%; }
    table { display: grid; grid-template-rows: auto minmax(0, 1fr); max-height: inherit; }
    thead, tbody tr { display: table; table-layout: fixed; width: 100%; border-spacing: 0; }
    tbody { min-height: 0; overflow-y: auto; overscroll-behavior: contain; scrollbar-width: none; }
    tbody::-webkit-scrollbar { display: none; }
  }
  @media (max-width: 939px) {
    table, tbody, tr, th:first-child, td { display: block; width: 100%; }
    thead, .missing, .native-unit { display: none; }
    th, td { border: 0; }
    tr { padding: 6px 0; border-bottom: 1px solid var(--stroke); }
    .name { padding-left: 0; }
    .position { justify-content: space-between; gap: 10px; padding: 4px 6px 4px 39px; min-height: 44px; }
    .mobile-unit { display: inline; color: var(--ink); }
  }
</style>
