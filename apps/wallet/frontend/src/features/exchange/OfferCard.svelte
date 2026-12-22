<script lang="ts">
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import Monitor from '@lucide/svelte/icons/monitor';
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { effective, isMoney, namedPrice, ornText, parseRates, priceIn, type Money } from '../../services/market.ts';
  import { sharing } from '../collectables/share.ts';
  import { direct } from '../orienverse/market.ts';
  import { boardPath, findOffer, listed, watchBoard, type Board, type BoardOffer, type OfferRef } from './share.ts';

  // An Exchange offer shared in a post or a chat, as the Market has it now. Its button opens the
  // Exchange with the offer filled in; nothing is bought or sold from here.
  let { shared, sample }: {
    shared: OfferRef;
    /** In the share sheet: this offer, drawn the way everyone else will see it. */
    sample?: { offer: BoardOffer; solana: unknown };
  } = $props();
  const { t, format, settings } = display();
  const scope = sharing();
  let board = $state.raw<Board>();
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
    const read = untrack(() => scope?.offers) ?? (() => direct('GET', '/' + boardPath));
    return watchBoard(read, found => { if (found) board = found; failed = !found; });
  });

  const selling = $derived(shared.side === 'sell');
  const offer = $derived(sample?.offer ?? (board && findOffer(board, shared)));
  // The Market lists only so many sell offers: past that, one it leaves out may still be open.
  const cut = $derived(!!board && selling && board.offers.filter(o => o.side === 'sell').length >= listed);
  const gone = $derived(!sample && !!board && !offer && !cut);
  const unread = $derived(!offer && !gone && (failed || cut));
  const mine = $derived(!sample && !!offer && !!scope?.viewer && offer.maker === scope.viewer);
  const rates = $derived(parseRates(sample ? sample.solana : board?.solana));
  const money = $derived(effective(chosen, rates));
  const price = $derived(offer ? (money === 'sol' ? '' : namedPrice(offer.price, money, rates, settings.language) + ' · ') + priceIn(offer.price, 'sol', rates) : '—');
  const sol = (n: number) => n.toLocaleString(settings.language, n < 1 ? { maximumSignificantDigits: 4 } : { maximumFractionDigits: 4 });
  const trade = $derived(sample ? () => {} : scope?.trade);
  const action = $derived(t(selling ? 'Buy ORN' : 'Sell ORN'));
</script>

<div class="offer-card" class:over={gone} inert={!!sample} {@attach observe}>
  <div class="kind"><ArrowLeftRight size={14}/><span>{t('Orien Exchange')}</span><b>{t(selling ? 'Sell offer' : 'Buy order')}</b></div>
  {#if gone || unread}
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
    {#if offer && offer.filled > 0}
      <div class="fact"><span>{format('{0} of {1} ORN filled', ornText(offer.filled, settings.language, 4), ornText(offer.total, settings.language, 4))}</span></div>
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
    color: var(--ink); background: var(--surface); font-size: 13px; line-height: 1.4; text-align: left; font-variant-numeric: tabular-nums; }
  .kind, .fact, .deal { display: flex; align-items: baseline; justify-content: space-between; gap: 4px 12px; flex-wrap: wrap; padding: 10px 15px; }
  .kind { justify-content: flex-start; align-items: center; gap: 7px; color: var(--dim); }
  .kind :global(svg) { flex: none; }
  .kind b { margin-inline-start: auto; font-weight: 560; color: var(--ink); }
  .deal, .fact, .none, .act { border-top: 1px solid var(--stroke); }
  .deal { padding-block: 13px; }
  .deal strong { font-size: 21px; font-weight: 560; letter-spacing: -.03em; line-height: 1.25; }
  .deal small { color: var(--dim); font-size: 13px; font-weight: 440; letter-spacing: 0; }
  .fact { color: var(--dim); }
  .fact span { min-width: 0; overflow-wrap: anywhere; }
  .fact b { font-weight: 520; color: var(--ink); }
  .act { padding: 12px 15px; }
  /* On a phone: where the button would be, and where to go instead. */
  .desk { display: flex; align-items: center; justify-content: center; gap: 8px; min-height: 22px; font-size: 14px; font-weight: 560; }
  .desk :global(svg) { flex: none; color: var(--dim); }
  .act small, .none small { display: block; color: var(--dim); font-size: 12.5px; line-height: 1.45; }
  .none { display: grid; gap: 3px; padding: 14px 15px; }
  .none strong { font-size: 14px; font-weight: 560; }
  .over { color: var(--quiet); }
  /* The Exchange ticket's own Buy and Sell colours. */
  .go { display: block; width: 100%; min-height: 40px; padding: 8px 12px; border: 0; border-radius: 9px; font: inherit; font-size: 14px; font-weight: 600; cursor: pointer;
    color: #2b0d0d; background: color-mix(in srgb, var(--danger, #e5675d) 65%, var(--dim)); }
  .go.buy { color: #0c2216; background: color-mix(in srgb, var(--good, #5fd3a1) 82%, var(--dim)); }
  .go:enabled:hover { filter: brightness(1.07); }
  .go:focus-visible { outline: 2px solid var(--ink); outline-offset: 2px; }
  .go:disabled { opacity: .5; cursor: default; }
</style>
