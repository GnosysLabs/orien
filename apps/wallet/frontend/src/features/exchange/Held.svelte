<script lang="ts">
  import type { Template } from '../../labels.ts';
  import { display } from '../../preferences.svelte.ts';
  import { shown, type Order } from '../../services/exchange.ts';
  import { ornText } from '../../services/market.ts';
  import { cancelLines, clock, isHeld, partLines, saleLines, split, type Line } from './held.ts';

  // An order with a trade under way, in plain words: how much came, how much is waited for and
  // for what, and what happens to the money by when.
  let { order }: { order: Order } = $props();
  const d = display();
  const { format, settings } = d;
  // The orders are read every two seconds while one is under way, and with them the time.
  const now = $derived.by(() => { void order; return Date.now() / 1000; });
  const say = (line: Line) => format(line.label as Template, ...line.fills.map(fill =>
    'orn' in fill ? ornText(fill.orn, settings.language) : 'sol' in fill ? shown(fill.sol) : clock(fill.at, settings.language)));
  const buying = $derived(isHeld(order));
  const shares = $derived(split(order));
  const share = (orn: number) => ornText(orn, settings.language);
</script>

{#snippet told(lines: Line[])}
  <p>{#each lines as line, i}{#if i}{' '}{say(line)}{:else}<b>{say(line)}</b>{/if}{/each}</p>
{/snippet}

<div class="held">
  {#if buying}
    <div class="bar" aria-hidden="true">
      {#if shares.received}<i class="got" style:flex-grow={shares.received}></i>{/if}
      <i class="wait" style:flex-grow={shares.waiting}></i>
      {#if shares.listed}<i style:flex-grow={shares.listed}></i>{/if}
    </div>
    <ul>
      {#if shares.received}<li class="got">{format('{0} of {1} ORN received', share(shares.received), share(shares.total))}</li>{/if}
      <li class="wait">{format('{0} ORN waiting', share(shares.waiting))}</li>
      {#if shares.listed}<li>{format('{0} ORN on the order book', share(shares.listed))}</li>{/if}
    </ul>
    {#each order.parts ?? [] as part}{@render told(partLines(part, now))}{/each}
    {#if cancelLines(order, now).length}<p>{#each cancelLines(order, now) as line}{say(line)}{' '}{/each}</p>{/if}
  {:else}
    {@render told(saleLines(order, now))}
  {/if}
</div>

<style>
  .held { display: grid; gap: 7px; min-width: 0; color: var(--dim); font-size: 12.5px; line-height: 1.5; }
  .bar { display: flex; gap: 2px; height: 3px; margin-top: 2px; }
  .bar i { flex: 1 1 0; min-width: 3px; background: var(--stroke); }
  .bar .got { background: var(--good); }
  .bar .wait { background: repeating-linear-gradient(90deg, var(--ink) 0 5px, transparent 5px 8px); }
  ul { display: flex; flex-wrap: wrap; gap: 2px 18px; margin: 0; padding: 0; list-style: none; }
  li.got { color: var(--good); }
  li.wait { color: var(--ink); }
  p { margin: 0; max-width: 92ch; }
  b { font-weight: 490; color: var(--ink); }
</style>
