<script lang="ts">
  // Paying for an Orien or its food: Rays only, settled ones, taken by the
  // Market at once. The free shop accounts get it straight away, unpaid.
  import { onMount, untrack } from 'svelte';
  import Modal from '../../components/Modal.svelte';
  import Ray from '../../components/Ray.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Act } from '../../services/messages.ts';
  import { zone, type PetState } from '../../services/pets.ts';
  import { problem } from '../messages/model.ts';
  import Orien from './Orien.svelte';
  import { raysCost, raysShort } from './pay.ts';

  let { item, meals, offer, act, close, done }: {
    item: 'adopt' | 'food'; meals: number; offer: PetState; act: Act; close: () => void; done: (state: PetState, rays?: boolean) => void;
  } = $props();
  const { t, tr, format, settings } = display();
  const known = untrack(() => offer);
  const what = untrack(() => item), count = untrack(() => meals);
  const cost = raysCost(known, what, count);
  // A Market from before an Orien took Rays only names no Rays price: nothing can be paid.
  const shut = !known.free && cost === undefined;
  const short = cost === undefined ? 0 : raysShort(known, cost);
  const blocked = !!known.rays?.reason;
  const balance = known.rays?.balance ?? 0;
  const meal = known.prices.rays?.meal;
  // Another egg for the house: it hatches in Messages and the one there moves home.
  const another = what === 'adopt' && !!known.pet;
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));
  let stage = $state<'loading' | 'review' | 'paying'>(known.free ? 'loading' : 'review');
  let error = $state('');
  const say = (e: unknown) => typeof e === 'string' && /\s/.test(e) ? e : problem(e);

  // The free shop accounts get it at once, with no payment.
  async function free() {
    stage = 'loading';
    error = '';
    try {
      const answer = await act({ kind: 'petorder', item: what, meals: count, tz: zone() });
      if (answer.state) { done(answer.state); return; }
      throw 'unavailable';
    } catch (e) { error = say(e); }
    stage = 'review';
  }
  onMount(() => { if (known.free) void free(); });

  const payable = !known.free && cost !== undefined && !blocked && !short;
  const ready = $derived(stage === 'review' && payable);

  async function pay() {
    if (!ready) return;
    stage = 'paying';
    error = '';
    try {
      const answer = await act({ kind: 'petorder', item: what, meals: count, rays: true, tz: zone() });
      if (answer.state) { done(answer.state, true); return; }
      throw 'unavailable';
    } catch (e) { error = say(e); }
    stage = 'review';
  }
</script>

{#snippet foot()}
  {#if payable}
    <button class="action primary" disabled={!ready} onclick={pay}>{cost === 1 ? t('Pay 1 Ray') : format('Pay {0} Rays', numbers.format(cost ?? 0))}</button>
    <button class="action" disabled={stage === 'paying'} onclick={close}>{t('Cancel')}</button>
  {:else if known.free && stage === 'review'}
    <button class="action primary" onclick={free}>{t('Try again')}</button>
    <button class="action" onclick={close}>{t('Cancel')}</button>
  {:else if stage === 'review'}
    <button class="action primary" onclick={close}>{shut ? t('Close') : t('Cancel')}</button>
  {/if}
{/snippet}

<Modal title={another ? t('Adopt another Orien') : what === 'adopt' ? t('Adopt an Orien') : t('Buy food')}
  subtitle={ready ? t('Check the details, then confirm.') : undefined}
  {close} busy={stage === 'paying'} submit={ready ? pay : undefined} footer={foot}>
  <div class="hero" class:waiting={stage !== 'review'}>
    {#if what === 'adopt'}<Orien size={74}/>{/if}
    {#if known.free}<strong>{t('Free')}</strong>
    {:else if cost !== undefined}<strong>{numbers.format(cost)} <span>{cost === 1 ? 'Ray' : 'Rays'}</span></strong>{/if}
  </div>
  <!-- What it buys, then the Rays it comes from: one run of hairlines, edge to edge. -->
  <div class="lines">
    <div class="line">
      <span class="grow"><b>{what === 'adopt' ? t('An Orien egg') : count === 1 ? t('1 day of food') : format('{0} days of food', count)}</b>
        {#if another}<small>{format('Hatches in Messages. {0} moves into your house.', known.pet?.name ?? '')}</small>
        {:else if what === 'adopt'}<small>{t('Includes 3 days of food')}</small>
        {:else if meal !== undefined}<small>{meal === 1 ? t('1 Ray a day') : format('{0} Rays a day', numbers.format(meal))}</small>{/if}</span>
    </div>
    {#if !known.free && cost !== undefined}
      <dl>
        <div class:short={!!short || blocked}><dt>{t('Your settled Rays')}</dt><dd><Ray size={15}/>{numbers.format(balance)}</dd></div>
      </dl>
    {/if}
  </div>

  {#if shut}
    <p class="alert" role="alert">{t('Adopting isn’t open yet. Try again soon.')}</p>
  {:else if error}
    <p class="alert" role="alert">{tr(error)}</p>
  {:else if known.free}
    {#if stage === 'loading'}<p class="status" role="status">{t('Loading…')}</p>{/if}
  {:else if blocked}
    <p class="alert" role="alert">{format('To use Rays: {0}.', tr(known.rays?.reason ?? ''))}</p>
  {:else if short}
    <p class="alert" role="alert">{format('You need {0} more ready Rays.', short)}</p>
  {:else}
    <p class="fine">{format('{0} Rays left after.', numbers.format(balance - (cost ?? 0)))}</p>
  {/if}
</Modal>

<style>
  .hero { display: flex; align-items: center; justify-content: center; gap: 9px; padding: 0; }
  .hero strong { white-space: nowrap; font-size: 46px; font-weight: 600; letter-spacing: -.04em; line-height: 1.1; font-variant-numeric: tabular-nums; }
  .hero strong span { color: var(--dim); font-size: 15px; letter-spacing: normal; }
  .hero.waiting strong { animation: breathe 1.6s ease-in-out infinite; }
  @keyframes breathe { 50% { opacity: .55; } }
  /* Hairline rows run edge to edge across the dialog; text keeps the gutter. */
  .lines { margin: 2px -26px 0; border-top: 1px solid var(--divider); }
  .line { display: flex; align-items: center; gap: 12px; padding: 10px 26px; border-bottom: 1px solid var(--divider); }
  .grow { flex: 1; min-width: 0; display: grid; }
  .grow b { font-weight: 560; font-size: 13.5px; }
  .grow small { color: var(--dim); font-size: 11.5px; }
  dl { display: grid; margin: 0; padding: 0; }
  dl div { display: flex; align-items: center; justify-content: space-between; gap: 14px; padding: 11px 26px; border-bottom: 1px solid var(--divider); }
  dt { color: var(--dim); }
  dd { margin: 0; display: inline-flex; align-items: center; gap: 6px; font-weight: 570; font-variant-numeric: tabular-nums; text-align: right; }
  .short dd { color: var(--quiet); }
  .alert, .status { padding: 11px 14px; border-radius: 12px; background: var(--surface); border: 1px solid var(--stroke); line-height: 1.5; color: var(--ink); }
  .fine { color: var(--dim); font-size: 12.5px; line-height: 1.55; margin: 0; }
  @media (prefers-reduced-motion: reduce) { .hero.waiting strong { animation: none; } }
</style>
