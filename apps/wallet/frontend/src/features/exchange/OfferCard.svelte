<script lang="ts">
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Monitor from '@lucide/svelte/icons/monitor';
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { effective, isMoney, namedPrice, ornText, parseRates, priceIn, type Money } from '../../services/market.ts';
  import { sharing } from '../collectables/share.ts';
  import { direct } from '../orienverse/market.ts';
  import { ago } from './clock.ts';
  import { ended, findOffer, listed, watchBoard, type Board, type BoardOffer, type OfferRef, type Outcome, type OutcomeState } from './share.ts';

  // An Exchange offer shared in a post or a chat, as the Market has it now. Its button opens the
  // Exchange with the offer filled in; nothing is bought or sold from here. Once the order has ended
  // the card says how, and keeps what it was for.
  let { shared, sample }: {
    shared: OfferRef;
    /** In the share sheet: this offer, drawn the way everyone else will see it. */
    sample?: { offer: BoardOffer; solana: unknown };
  } = $props();
  const d = display();
  const { t, format, settings } = d;
  const scope = sharing();
  let board = $state.raw<Board>();
  // What became of it: `null` when the Market can't say, nothing until it was asked.
  let outcome = $state.raw<Outcome | null>();
  let failed = $state(false);
  let near = $state(false);
  // The money the Exchange shows prices in on this device.
  const chosen: Money = (() => {
    try { const saved = localStorage.getItem('ex-cur'); return isMoney(saved) ? saved : 'usd'; } catch { return 'usd'; }
  })();

  // Read only while the card is on screen.
  function observe(node: HTMLElement) {
    let visible = false;
    const sync = () => near = visible && !document.hidden;
    const observer = new IntersectionObserver(entries => { visible = entries[entries.length - 1]!.isIntersecting; sync(); }, { rootMargin: '200px' });
    observer.observe(node);
    document.addEventListener('visibilitychange', sync);
    return () => { document.removeEventListener('visibilitychange', sync); observer.disconnect(); };
  }
  $effect(() => {
    if (!near || sample) return;
    const read = untrack(() => scope?.offers) ?? (path => direct('GET', '/' + path));
    return watchBoard(read, shared, (found, became) => { if (found) board = found; failed = !found; outcome = became; });
  });

  const selling = $derived(shared.side === 'sell');
  // An order that ended stays ended, even while the list read a moment before still has it.
  const over = $derived(!sample && ended(outcome) ? outcome! : undefined);
  const offer = $derived(sample?.offer ?? (over ? undefined : board && findOffer(board, shared, outcome)));
  // The Market lists only so many sell offers: past that, one it leaves out may still be open.
  const cut = $derived(!!board && selling && board.offers.filter(o => o.side === 'sell').length >= listed);
  // Still up but not to be taken now, or its last part is being traded.
  const held = $derived(!sample && !offer && !over && outcome && (outcome.state === 'trading' || (board && !cut)) ? outcome : undefined);
  const past = $derived(over ?? held);
  // The Market can't say what became of it: one that is older than this, or no such order.
  const gone = $derived(!sample && !!board && !offer && !past && !cut && outcome === null);
  const unread = $derived(!offer && !past && !gone && (failed || cut));
  // The list counts a buy order's parts still being traded as filled, and says nothing of a sell offer's.
  const part = $derived(!sample && outcome ? { filled: outcome.filled, total: outcome.orn } : { filled: offer?.filled ?? 0, total: offer?.total ?? 0 });
  const mine = $derived(!sample && !!offer && !!scope?.viewer && offer.maker === scope.viewer);
  const rates = $derived(parseRates(sample ? sample.solana : board?.solana));
  const money = $derived(effective(chosen, rates));
  const price = $derived(offer ? (money === 'sol' ? '' : namedPrice(offer.price, money, rates, settings.language) + ' · ') + priceIn(offer.price, 'sol', rates) : '—');
  const sol = (n: number) => n.toLocaleString(settings.language, n < 1 ? { maximumSignificantDigits: 4 } : { maximumFractionDigits: 4 });
  const filled = $derived(past?.state === 'filled');
  const became = { filled: 'Order filled', trading: 'Trade under way', withdrawn: 'Order withdrawn', expired: 'Order expired', refunded: 'Trade not completed',
    joined: 'Joined with another order', open: 'Not on the order book right now' } as const satisfies Record<OutcomeState, string>;
  // What it sold for, in dollars of that day. Any other order's price is in SOL alone: no trade set it.
  const paid = $derived.by(() => {
    if (!past) return '';
    const each = past.sol / past.orn, then = filled && chosen !== 'sol' && past.usd && past.filledSol ? { usd: past.usd / past.filledSol } : undefined;
    return (then ? namedPrice(each, 'usd', then, settings.language) + ' · ' : '') + priceIn(each, 'sol', {});
  });
  const trade = $derived(sample ? () => {} : scope?.trade);
  const action = $derived(t(selling ? 'Buy ORN' : 'Sell ORN'));
</script>

<div class="offer-card" class:over={gone || (past && !filled)} inert={!!sample} {@attach observe}>
  <div class="kind"><ArrowLeftRight size={14}/><span>{t('Orien Exchange')}</span><b>{t(selling ? 'Sell offer' : 'Buy order')}</b></div>
  {#if past}
    <div class="became" class:filled>
      {#if filled}<CircleCheck size={17}/>{/if}<strong>{t(became[past.state])}</strong>
      {#if filled && past.at}<span>{ago(past.at, d)}</span>{/if}
      {#if past.state === 'refunded'}<small>{t('Both sides got their coins back.')}</small>{/if}
    </div>
    <div class="deal">
      <strong>{ornText(past.orn, settings.language, 4)} <small>ORN</small></strong>
      <strong>{sol(past.sol)} <small>SOL</small></strong>
    </div>
    <div class="fact"><span>{t('Price per ORN')}</span><b>{paid}</b></div>
    {#if !filled && past.filled > 0}
      <div class="fact"><span>{format('{0} of {1} ORN filled', ornText(past.filled, settings.language, 4), ornText(past.orn, settings.language, 4))}</span></div>
    {/if}
  {:else if gone || unread}
    <div class="none">
      <strong>{t(gone ? 'Not on the order book right now' : "This offer can't be read just now.")}</strong>
      {#if gone}<small>{t('It was filled, withdrawn, or has ended.')}</small>{/if}
    </div>
  {:else}
    <div class="deal">
      <strong>{offer ? ornText(offer.orn, settings.language, 4) : '—'} <small>ORN</small></strong>
      <strong>{offer ? sol(offer.sol) : '—'} <small>SOL</small></strong>
    </div>
    <div class="fact"><span>{t('Price per ORN')}</span><b>{price}</b></div>
    {#if offer && part.filled > 0}
      <div class="fact"><span>{format('{0} of {1} ORN filled', ornText(part.filled, settings.language, 4), ornText(part.total, settings.language, 4))}</span></div>
    {/if}
    <div class="fact"><span dir="auto">{offer?.name ? format(selling ? 'Offer from {0}' : 'Order from {0}', offer.name) : t(selling ? 'Sell offer' : 'Buy order')}</span>
      {#if mine}<b>{t('Your offer')}</b>{:else if offer && !offer.online}<b>{t('Seller offline')}</b>{/if}</div>
    {#if !mine}
      <div class="act">
        {#if !trade}<div class="desk"><Monitor size={15}/><span>{t('Trade on desktop')}</span></div>
        {:else if offer && !offer.online}<small>{t("You can buy it when the seller's wallet is open again.")}</small>
        {:else}<button type="button" class="go" class:buy={selling} disabled={!offer} onclick={() => { if (offer) trade(offer); }}>{action}</button>{/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  /* The same frame as a shared collectable or video, ruled inside like the Exchange. */
  .offer-card { box-sizing: border-box; width: 100%; min-width: min(290px, 100%); max-width: 420px; margin-top: 7px; border: 1px solid var(--stroke); border-radius: 15px; overflow: hidden;
    color: var(--ink); background: var(--surface); font-size: calc(13px * var(--chat-text, 1)); line-height: 1.4; text-align: left; font-variant-numeric: tabular-nums; }
  .kind, .fact, .deal { display: flex; align-items: baseline; justify-content: space-between; gap: 4px 12px; flex-wrap: wrap; padding: 10px 15px; }
  .kind { justify-content: flex-start; align-items: center; gap: 7px; color: var(--dim); }
  .kind :global(svg) { flex: none; }
  .kind b { margin-inline-start: auto; font-weight: 560; color: var(--ink); }
  .deal, .fact, .none, .act { border-top: 1px solid var(--stroke); }
  .deal { padding-block: 13px; }
  .deal strong { font-size: calc(21px * var(--chat-text, 1)); font-weight: 560; letter-spacing: -.03em; line-height: 1.25; }
  .deal small { color: var(--dim); font-size: calc(13px * var(--chat-text, 1)); font-weight: 440; letter-spacing: 0; }
  .fact { color: var(--dim); }
  .fact span { min-width: 0; overflow-wrap: anywhere; }
  .fact b { font-weight: 520; color: var(--ink); }
  .act { padding: 12px 15px; }
  /* On a phone: where the button would be, and where to go instead. */
  .desk { display: flex; align-items: center; justify-content: center; gap: 8px; min-height: 22px; font-size: calc(14px * var(--chat-text, 1)); font-weight: 560; }
  .desk :global(svg) { flex: none; color: var(--dim); }
  .act small, .none small { display: block; color: var(--dim); font-size: calc(12.5px * var(--chat-text, 1)); line-height: 1.45; }
  .none { display: grid; gap: 3px; padding: 14px 15px; }
  .became { display: flex; align-items: center; flex-wrap: wrap; gap: 2px 8px; padding: 11px 15px; border-top: 1px solid var(--stroke); font-size: calc(14px * var(--chat-text, 1)); }
  .became strong { font-weight: 560; }
  .became span { margin-inline-start: auto; color: var(--dim); font-size: calc(12.5px * var(--chat-text, 1)); }
  .became small { flex-basis: 100%; color: var(--dim); font-size: calc(12.5px * var(--chat-text, 1)); line-height: 1.45; }
  .became :global(svg) { flex: none; }
  .became.filled { color: var(--good, #5fd3a1); background: color-mix(in srgb, var(--good, #5fd3a1) 9%, transparent); }
  .became.filled strong { font-weight: 600; }
  .over .deal strong, .over .fact b { color: var(--dim); }
  .none strong { font-size: calc(14px * var(--chat-text, 1)); font-weight: 560; }
  .over { color: var(--quiet); }
  /* The Exchange ticket's own Buy and Sell colours. */
  .go { display: block; width: 100%; min-height: 40px; padding: 8px 12px; border: 0; border-radius: 9px; font: inherit; font-size: calc(14px * var(--chat-text, 1)); font-weight: 600; cursor: pointer;
    color: #2b0d0d; background: color-mix(in srgb, var(--danger, #e5675d) 65%, var(--dim)); }
  .go.buy { color: #0c2216; background: color-mix(in srgb, var(--good, #5fd3a1) 82%, var(--dim)); }
  .go:enabled:hover { filter: brightness(1.07); }
  .go:focus-visible { outline: 2px solid var(--ink); outline-offset: 2px; }
  .go:disabled { opacity: .5; cursor: default; }
</style>
