<script lang="ts">
  import ArrowDownLeft from '@lucide/svelte/icons/arrow-down-left';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import Layers from '@lucide/svelte/icons/layers';
  import Pickaxe from '@lucide/svelte/icons/pickaxe';
  import { formatAmount } from '../../services/amount.ts';
  import { display } from '../../preferences.svelte.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { named } from '../looks/looks.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import { describe, displayedAmount, isTrade, shortName, type Row } from './activity.ts';

  let { entry, clock, unit, selected, select }: {
    entry: Row; clock: Intl.DateTimeFormat; unit: string;
    selected: boolean; select: (entry: Row) => void;
  } = $props();
  const view = display();
  const { t } = view;
  const row = $derived(describe(entry));
  const party = $derived(entry.kind === 'fees' ? entry.name : shortName(entry));
  const received = $derived(entry.direction === 'received');
  // A known Orien account's name colour and font, from the Rays shop.
  const look = $derived(entry.avatar && !entry.avatar.kind && entry.avatar.look !== null ? lookOf({ id: entry.avatar.id, name: entry.avatar.name }) : undefined);
  const date = $derived(new Date(entry.time * 1000));
  const label = $derived(party || t(row.title));
  const type = $derived(party ? t(row.title) : entry.kind === 'mining' ? t('Hourly payout') : t(row.subtitle));
</script>

<button data-payment class:selected aria-pressed={selected} onclick={() => select(entry)}>
  <span class="who">
    {#if entry.avatar}
      <Avatar {...entry.avatar} size={28}/>
    {:else}
      <span class="symbol" aria-hidden="true">
        {#if entry.kind === 'mining'}<Pickaxe size={16}/>
        {:else if isTrade(entry)}<ArrowLeftRight size={16}/>
        {:else if entry.kind === 'fees' || entry.note || entry.kind === 'unstaked'}<Layers size={16}/>
        {:else if received}<ArrowDownLeft size={16}/>
        {:else}<ArrowUpRight size={16}/>{/if}
      </span>
    {/if}
    <strong use:named={look}>{label}</strong>
  </span>
  <span class="type">{type}</span>
  <time datetime={date.toISOString()}>{clock.format(date)}</time>
  <span class="figure" class:received>{received ? '+' : '−'}{formatAmount(displayedAmount(entry), view.expanded || unit !== 'ORN')} <small>{unit}</small></span>
</button>

<style>
  button {
    /* The name's glow extends into its padding. Keep the gap between tracks
       so it survives name fitting and every font and glow combination. */
    display: grid; grid-template-columns: minmax(0, 35fr) minmax(0, 25fr) minmax(0, 15fr) minmax(0, 25fr);
    column-gap: 16px; align-items: center;
    min-height: 47px; font-size: 13.5px; position: relative; text-align: left;
    border-bottom: 1px solid var(--divider); scroll-margin: 40px;
    /* Row lines run edge to edge; the columns keep the page gutter. */
    width: calc(100% + var(--gutter, 0px) * 2); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px);
  }
  button:last-child, .selected { border-color: transparent; }
  button:hover, .selected { isolation: isolate; }
  button:hover::before, .selected::before { content: ''; position: absolute; z-index: -1; inset: -1px 0 0; background: var(--surface); }
  button.selected::before { background: var(--selected); }
  .selected::after { content: ''; position: absolute; left: 0; height: 22px; width: 2px; border-radius: 2px; background: var(--accent); }
  .who { display: flex; align-items: center; gap: 10px; min-width: 0; }
  .symbol { display: grid; place-items: center; flex: 0 0 28px; color: var(--dim); }
  strong, .type, time { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  strong { font-weight: 475; }
  .type, time { color: var(--dim); font-size: 12.5px; }
  .figure { text-align: right; font-weight: 480; font-size: 13px; font-variant-numeric: tabular-nums; letter-spacing: -.002em; }
  small { font-size: 11px; color: var(--dim); font-weight: 420; margin-left: 2px; }
  .received { color: var(--good); }
  @container activity (max-width: 520px) {
    button { grid-template-columns: minmax(0, 55fr) minmax(0, 45fr); min-height: 62px; padding-block: 9px; gap: 3px 12px; }
    .who { gap: 8px; }
    .figure { grid-column: 2; grid-row: 1; }
    .type { padding-left: 36px; }
    time { text-align: right; padding: 0; }
    .selected::after { height: 28px; top: calc(50% - 14px); }
  }
</style>
