<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { pricePerOrn, shown, type Offer } from '../../services/exchange.ts';
  import { toUnits } from '../../services/staking.ts';
  import { shortAddress } from '../../services/explorer.ts';
  import Loading from '../staking/Loading.svelte';
  import type { ExchangeSession } from './session.svelte.ts';

  let { session, sell }: { session: ExchangeSession; sell: (offer: Offer) => void } = $props();
  const { t, format, settings } = display();
  const book = $derived(session.book);
  // The best price for someone selling ORN is the most SOL for each one.
  const offers = $derived([...(book?.offers ?? [])].sort((a, b) => {
    const x = toUnits(a.price) ?? 0n, y = toUnits(b.price) ?? 0n;
    return x === y ? a.id - b.id : x > y ? -1 : 1;
  }));
  const dollars = (price: string) => {
    const rate = book?.solUsd;
    const n = Number(price);
    return rate && Number.isFinite(n) && n > 0
      ? '≈ ' + (n * rate).toLocaleString(settings.language, { style: 'currency', currency: 'USD', maximumSignificantDigits: 3 }) : '';
  };
  const who = (offer: Offer) => offer.name || shortAddress(offer.seller);
</script>

<p class="lede">{t('People who want to buy ORN with SOL. Pick one and sell them all or part of it.')}</p>
{#if book && !book.signedIn}
  <p class="problem" role="alert">{t('Sign in to Orien Network under Community to use the exchange.')}</p>
{:else if book && !book.open}
  <p class="problem" role="status">{t('The exchange is closed right now.')}</p>
{/if}
{#if !book}
  {#if session.problem}<p class="problem" role="alert">{session.problem}</p>{:else}<p class="empty"><Loading/></p>{/if}
{:else if !offers.length}
  <p class="empty">{t('No one is buying ORN right now.')}</p>
{:else}
  <ul>
    {#each offers as offer (offer.id)}
      <li class:mine={offer.mine}>
        <div class="who"><b>{who(offer)}</b>{#if offer.mine}<small>{t('Your order')}</small>{/if}</div>
        <div class="num"><b>{shown(offer.orn)} ORN</b><small>{t('left to buy')}</small></div>
        <div class="num"><b>{shown(offer.sol)} SOL</b><small>{t('they pay')}</small></div>
        <div class="num"><b>{pricePerOrn(toUnits(offer.orn), toUnits(offer.sol)) ?? '—'} SOL</b>
          <small>{dollars(offer.price) || t('per ORN')}</small></div>
        <button class="action primary" disabled={offer.mine || !book.open || !book.signedIn} onclick={() => sell(offer)}>{t('Sell ORN')}</button>
      </li>
    {/each}
  </ul>
{/if}
{#if book}<p class="fine">{format('The most one order can be is {0} SOL.', shown(book.maxOrderSol))}</p>{/if}

<style>
  .lede { max-width: 640px; margin: 20px 0 0; }
  p { color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  .fine { margin: 20px 0 0; }
  .empty { padding: 40px 0; text-align: center; }
  .problem { margin: 18px 0 0; padding: 10px 12px; background: var(--surface); color: var(--quiet); border-radius: 6px; }
  ul { list-style: none; margin: 14px 0 0; padding: 0; display: grid; gap: 8px; }
  li { display: grid; grid-template-columns: minmax(0, 1.3fr) repeat(3, minmax(0, 1fr)) auto; gap: 14px; align-items: center;
    padding: 12px 16px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 14px; }
  li.mine { opacity: .7; }
  .who { min-width: 0; display: grid; }
  .who b { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-weight: 600; }
  .num { display: grid; min-width: 0; }
  .num b { font-weight: 600; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  small { color: var(--dim); font-size: 12px; }
  .primary { background: var(--ink); color: var(--background); min-height: 34px; }
  .primary:enabled:hover { background: var(--accent); color: var(--background); }
  @media (max-width: 760px) {
    li { grid-template-columns: repeat(3, minmax(0, 1fr)); }
    .who { grid-column: 1 / 3; }
    .primary { grid-column: 3; grid-row: 1; }
  }
</style>
