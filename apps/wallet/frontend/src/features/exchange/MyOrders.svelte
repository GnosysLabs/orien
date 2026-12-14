<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { isFinished } from '../../services/exchange.ts';
  import Loading from '../staking/Loading.svelte';
  import FindFunds from './FindFunds.svelte';
  import OrderRow from './OrderRow.svelte';
  import type { ExchangeSession } from './session.svelte.ts';

  let { session, pay }: { session: ExchangeSession; pay: (id: string) => void } = $props();
  const { t } = display();
  const newest = (a: { created: number }, b: { created: number }) => b.created - a.created;
  const live = $derived(session.orders.filter(o => !isFinished(o)).sort(newest));
  const old = $derived(session.orders.filter(isFinished).sort(newest));
</script>

{#if !session.mine}
  {#if session.problem}<p class="problem" role="alert">{session.problem}</p>{:else}<p class="empty"><Loading/></p>{/if}
{:else if !session.mine.signedIn}
  <p class="problem" role="alert">{t('Sign in to Orien Network under Community to use the exchange.')}</p>
{:else if !session.orders.length}
  <p class="empty">{t('No orders yet. Buy ORN, or sell to an order on the order book.')}</p>
{:else}
  {#if live.length}<ul>{#each live as order (order.id)}<OrderRow {session} {order} {pay}/>{/each}</ul>{/if}
  {#if old.length}
    <details>
      <summary>{t('Finished')} · {old.length}</summary>
      <ul>{#each old as order (order.id)}<OrderRow {session} {order} {pay}/>{/each}</ul>
    </details>
  {/if}
{/if}
<FindFunds {session}/>

<style>
  ul { list-style: none; margin: 18px 0 0; padding: 0; display: grid; gap: 8px; }
  p { color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  .empty { padding: 40px 0; text-align: center; }
  .problem { margin: 18px 0 0; padding: 10px 12px; background: var(--surface); color: var(--quiet); border-radius: 6px; }
  details { margin-top: 18px; }
  summary { cursor: pointer; color: var(--dim); font-size: 12.5px; }
  summary:hover { color: var(--ink); }
</style>
