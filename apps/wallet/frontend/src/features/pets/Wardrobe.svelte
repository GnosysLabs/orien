<script lang="ts">
  // Dressing your Orien, in its chat. Its outfits are Rays shop items (the
  // shop's Outfits tab sells the same ones): pick across the five slots and
  // it tries them on at once, owned or not; nothing is bought until you say
  // so. Pay in Rays, or the same number in ORN from a verified wallet
  // (ShopPay). What it has on shows wherever it appears.
  import { onMount } from 'svelte';
  import Ray from '../../components/Ray.svelte';
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem, type ShopOrder, type Slot } from '../../services/community.ts';
  import type { Pet } from '../../services/pets.ts';
  import type { FeedState } from '../community/feed.svelte.ts';
  import ShopPay from '../community/ShopPay.svelte';
  import { ornIssue } from '../community/shopPay.ts';
  import { tipWallet } from '../community/tips.ts';
  import { byId, items, slotName, type Item } from '../looks/looks.ts';
  import { useMessages } from '../messages/mailbox.svelte.ts';
  import Orien from './Orien.svelte';
  import { OUTFIT_SLOTS, outfitOf, type Outfit, type OutfitSlot } from './outfits.ts';

  let { pet, shop: f, wide, done, dressed }: {
    pet: Pet; shop: FeedState; wide: boolean; done: () => void; dressed: (outfit: Outfit | null) => void;
  } = $props();
  const { t, tr, format, join, lookName, settings } = display();
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));
  const list = $derived(new Intl.ListFormat(settings.language, { type: 'unit' }));
  const { wallet: current } = useMessages();

  let slot = $state<OutfitSlot>('hat');
  let trying = $state<Outfit>({});
  let method = $state<'rays' | 'orn' | null>(null);
  let paying = $state<{ items: (Item & { price: number })[]; wearing: [Slot, string | null][] }>();
  let note = $state('');
  let issue = $state('');
  let hop = $state(false);

  const shop = $derived(f.shop);
  const sold = $derived(new Map(shop?.items.map(i => [i.id, i]) ?? []));
  // The desktop app hands whole-unit fields over as text, so prices are read as numbers.
  const priceOf = (id: string) => Number(sold.get(id)?.price ?? 0);
  const catalog = $derived(items.filter(i => sold.has(i.id) && (OUTFIT_SLOTS as readonly string[]).includes(i.slot))
    .map(i => ({ ...i, price: priceOf(i.id) })));
  const rack = $derived(catalog.filter(i => i.slot === slot));
  // What it has on: the shop's word once loaded, the chat's until then.
  const base = $derived<Outfit>((shop ? outfitOf(shop.outfit) : pet.outfit) ?? {});
  const look = $derived<Outfit>({ ...base, ...trying });
  const owns = (id: string) => !!shop?.free || !!sold.get(id)?.owned;
  const changes = $derived(OUTFIT_SLOTS.filter(s => s in trying && (look[s] ?? null) !== (base[s] ?? null))
    .map(s => ({ slot: s, id: look[s] ?? null })));
  const buying = $derived(changes.filter(c => c.id && !owns(c.id)).map(c => c.id!));
  const cost = $derived(shop?.free ? 0 : buying.reduce((sum, id) => sum + priceOf(id), 0));
  const short = $derived(Math.max(0, Math.ceil(cost - (shop?.balance ?? 0))));
  const blocked = $derived(!!shop && !shop.free && !shop.eligible && buying.length > 0);
  // ORN comes from the wallet open now, as for an Orien's food.
  const wallet = $derived.by(() => { const { snapshot, payments } = current(); return tipWallet({ payments }, snapshot); });
  const ornOff = $derived(ornIssue(shop, wallet, cost));
  const choosing = $derived(!!shop && !shop.free && buying.length > 0);
  const payWith = $derived(method ?? ((short || blocked) && !ornOff ? 'orn' : 'rays'));
  const locked = $derived(!shop || !!f.pending.shop || !!paying || (choosing && (payWith === 'orn' ? !!ornOff : !!short || blocked)));
  const label = $derived(f.pending.shop ? t('Loading…')
    : buying.length ? (shop?.free ? t('Wear these') : format(payWith === 'orn' ? 'Buy and wear · {0} ORN' : 'Buy and wear · {0} Rays', numbers.format(cost)))
    : changes.every(c => !c.id) ? t('Take off') : t('Wear these'));
  const plain = $derived<Record<OutfitSlot, string>>({
    hat: t('No hat'), face: t('Nothing on its face'), neck: t('Nothing round its neck'), back: t('Nothing on its back'), aura: t('No aura'),
  });
  const wearing = $derived(OUTFIT_SLOTS.map(s => base[s]).filter((id): id is string => !!id && byId.has(id)));
  // Head, face and neck read best close up; wings and auras need the whole Orien.
  const near = (s: OutfitSlot) => s === 'hat' || s === 'face' || s === 'neck';

  onMount(() => { void f.loadShop(); });

  function pick(item: Item | null) {
    note = issue = '';
    const id = item?.id ?? null, on = look[slot] ?? null;
    if (on === id) {
      // Clicking what's on: back to what it wore, or off when that was it.
      if (id && (base[slot] ?? null) === id) trying = { ...trying, [slot]: null };
      else { const { [slot]: _, ...rest } = trying; trying = rest; }
    } else trying = { ...trying, [slot]: id };
  }

  function finished(text: string) {
    trying = {};
    method = null;
    note = text;
    hop = true;
    setTimeout(() => hop = false, 800);
    dressed(outfitOf(f.shop?.outfit));
  }

  async function confirm() {
    if (!shop || locked) return;
    note = issue = '';
    const ids = buying, on = changes.filter(c => !c.id || owns(c.id)).map(c => [c.slot, c.id] as [Slot, string | null]);
    if (ids.length && payWith === 'orn' && !shop.free) {
      paying = { items: catalog.filter(i => ids.includes(i.id)), wearing: on };
      return;
    }
    if (ids.length && !(await f.buy(ids))) { issue = f.issue || problem('refused'); return; }
    if (on.length && !(await f.wear(on))) { issue = f.issue || problem('refused'); return; }
    finished(ids.length === 1 ? format('{0} is yours.', lookName(byId.get(ids[0]!)?.label ?? '')) : ids.length ? t('They’re yours.')
      : on.every(([, id]) => !id) ? t('Taken off.') : t('Wearing them now.'));
  }

  /** An ORN order the network has shown paid: what it gave, and any ORN on its way back. */
  async function paid(order: ShopOrder, plan: NonNullable<typeof paying>) {
    if (paying === plan) paying = undefined;
    if (order.status !== 'done') {
      issue = order.refund?.orn ? format('That couldn’t be given, so {0} ORN is on its way back to your wallet.', order.refund.orn)
        : t('That couldn’t be given, so its ORN is on its way back to your wallet.');
      return;
    }
    if (plan.wearing.length) await f.wear(plan.wearing);
    finished(order.given.length === 1 ? format('{0} is yours.', lookName(byId.get(order.given[0]!)?.label ?? '')) : t('They’re yours.'));
  }

  function status(item: Item) {
    if ((base[item.slot as OutfitSlot] ?? null) === item.id) return t('Wearing');
    if (shop?.free) return t('Free');
    const owned = sold.get(item.id);
    if (owned?.gift_from) return format('Gift from {0}', owned.gift_from);
    return owned?.owned ? t('Owned') : format('{0} Rays', item.price);
  }
</script>

<div class="dress" class:wide>
  <div class="rack">
    <div class="tabs" role="tablist" aria-label={format('Dress {0}', pet.name ?? '')}>
      {#each OUTFIT_SLOTS as s (s)}
        <button role="tab" aria-selected={slot === s} onclick={() => slot = s}>
          {lookName(slotName[s])}
          {#if (look[s] ?? null) !== (base[s] ?? null)}<i class="dot" aria-hidden="true"></i>{/if}
        </button>
      {/each}
    </div>
    {#if !shop}
      <p class="quiet" role="status">{f.shopIssue ? tr(f.shopIssue) : t('Loading…')}
        {#if f.shopIssue}<button class="action tiny" onclick={() => f.loadShop()}>{t('Try again')}</button>{/if}</p>
    {:else}
      <div class="grid">
        <button class="cell" aria-pressed={!look[slot]} onclick={() => pick(null)}>
          <span class="sample" class:near={near(slot)}>
            <Orien seed={pet.seed} stage={pet.stage} outfit={{ ...look, [slot]: null }} close={near(slot)} size={near(slot) ? 66 : 92}/>
          </span>
          <span class="label">{plain[slot]}</span>
          <span class="state" class:have={!base[slot]}>{base[slot] ? t('Take off') : t('Wearing')}</span>
        </button>
        {#each rack as item (item.id)}
          <button class="cell" data-id={item.id} aria-pressed={(look[slot] ?? null) === item.id} onclick={() => pick(item)}>
            <span class="sample" class:near={near(slot)}>
              <Orien seed={pet.seed} stage={pet.stage} outfit={{ ...look, [slot]: item.id }} close={near(slot)} size={near(slot) ? 66 : 92}/>
            </span>
            <span class="label">{lookName(item.label)}</span>
            <span class="state" class:have={owns(item.id) || (base[slot] ?? null) === item.id}>{status(item)}</span>
          </button>
        {/each}
      </div>
    {/if}
  </div>

  <aside class="fitting">
    <div class="mirror">
      <Orien seed={pet.seed} stage={pet.stage} mood={pet.mood} outfit={look} {hop} size={wide ? 200 : 150} label={pet.name ?? undefined}/>
    </div>
    <div class="checkout">
      {#each changes as change (change.slot)}
        {@const item = change.id ? byId.get(change.id) : undefined}
        <div class="change">
          <span class="slot">{lookName(slotName[change.slot])}</span>
          <span class="grow">{item ? lookName(item.label) : plain[change.slot]}</span>
          <span class="muted">{!item ? t('Take off') : owns(item.id) ? t('Owned') : shop?.free ? t('Free')
            : format(payWith === 'orn' ? '{0} ORN' : '{0} Rays', priceOf(item.id))}</span>
        </div>
      {:else}
        {#if note}<p class="done" role="status">{note}</p>{/if}
        <p class="hint">{wearing.length
          ? format('{0} has on: {1}.', pet.name ?? '', list.format(wearing.map(id => lookName(byId.get(id)!.label))))
          : join(t('Pick items to try them on together. Nothing is bought until you say so.'), !!shop && !shop.free && t('Pay with Rays or ORN.'))}</p>
      {/each}
      {#if choosing && shop}
        <div class="pay" role="radiogroup" aria-label={t('Pay with')}>
          <button role="radio" aria-checked={payWith === 'rays'} onclick={() => method = 'rays'}>
            <Ray size={18}/>
            <span><b>{format('{0} Rays', numbers.format(cost))}</b><small class:off={blocked || !!short}>{blocked ? t('Can’t use Rays now')
              : short ? format('{0} more needed', short) : format('{0} ready', numbers.format(shop.balance))}</small></span>
          </button>
          <button role="radio" aria-checked={payWith === 'orn'} onclick={() => method = 'orn'}>
            <Mark size={18}/>
            <span><b>{format('{0} ORN', numbers.format(cost))}</b><small class:off={!!ornOff}>{ornOff ? t('Not available')
              : wallet?.name ? format('from {0}', wallet.name) : t('from this wallet')}</small></span>
          </button>
        </div>
        {#if payWith === 'orn' && ornOff}<p class="hint" role="alert">{tr(ornOff)}</p>
        {:else if payWith === 'rays' && blocked}<p class="hint" role="alert">{t('Your account can’t shop right now.')}</p>
        {:else if payWith === 'rays' && short}
          <p class="hint" role="alert">{join(format('You need {0} more ready Rays.', short), !!shop.on_hold && t('New Rays are ready 3 days after you earn them.'),
            !ornOff && t('Or pay with ORN.'))}</p>
        {/if}
      {/if}
      {#if issue}<p class="hint" role="alert">{tr(issue)}</p>{/if}
      <div class="buttons">
        {#if changes.length}
          <button class="action primary" disabled={locked} onclick={confirm}>{label}</button>
          <button class="action" onclick={() => { trying = {}; method = null; }}>{t('Reset')}</button>
        {:else}
          <button class="action primary" onclick={done}>{t('Done')}</button>
        {/if}
      </div>
      {#if choosing && payWith === 'orn' && !ornOff}<small>{t('Plus the network fee. Rays you earn are the better deal.')}</small>
      {:else if choosing && !short && !blocked}<small>{format('{0} Rays left after. Items are yours for good.', numbers.format((shop?.balance ?? 0) - cost))}</small>{/if}
    </div>
  </aside>
</div>

{#if paying}
  {@const plan = paying}
  <ShopPay items={plan.items} payer={() => wallet} close={() => { if (paying === plan) paying = undefined; }} done={order => paid(order, plan)}/>
{/if}

<style>
  .dress { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
  .dress.wide { grid-template-columns: minmax(0, 1fr) clamp(300px, 36%, 360px); grid-template-rows: minmax(0, 1fr); }
  .rack { --gutter: clamp(18px, 2.2vw, 30px); min-height: 0; min-width: 0; overflow-y: auto; overscroll-behavior: contain; }
  .dress:not(.wide) .rack { grid-row: 2; }
  /* Tabs, then a table of hairlines, each edge to edge. */
  .tabs { display: flex; gap: 20px; padding: 0 var(--gutter); border-bottom: 1px solid var(--stroke); position: sticky; top: 0; z-index: 2;
    background: var(--background); overflow-x: auto; scrollbar-width: none; }
  .tabs::-webkit-scrollbar { display: none; }
  .tabs button { flex: none; display: flex; align-items: center; gap: 6px; padding: 14px 2px 12px; font-size: 13px; font-weight: 520;
    color: var(--dim); border-bottom: 2px solid transparent; }
  .tabs button[aria-selected=true] { color: var(--ink); border-color: var(--accent); }
  .dot { width: 5px; height: 5px; border-radius: 50%; background: var(--accent); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); overflow: hidden; }
  .cell { position: relative; display: flex; flex-direction: column; align-items: flex-start; gap: 3px; min-width: 0; text-align: left;
    padding: 12px 12px 13px var(--gutter); border-right: 1px solid var(--divider); border-bottom: 1px solid var(--divider); margin: 0 -1px -1px 0; }
  .cell:hover { background: color-mix(in oklab, var(--surface) 55%, transparent); }
  .cell[aria-pressed=true] { background: color-mix(in oklab, var(--accent) 7%, transparent); box-shadow: inset 0 -2px 0 var(--accent); }
  .sample { height: 98px; width: 100%; display: flex; align-items: flex-end; justify-content: center; margin-bottom: 6px; }
  .sample.near { align-items: center; }
  .label { font-size: 13px; font-weight: 550; color: var(--ink); }
  .state { font-size: 11.5px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .state.have { color: var(--accent); }
  .quiet { display: flex; align-items: center; gap: 10px; padding: 18px var(--gutter); margin: 0; color: var(--dim); font-size: 12.5px; }
  /* The fitting: the Orien in what's picked, then what it costs. */
  .fitting { --gutter: 22px; display: flex; flex-direction: column; min-height: 0; overflow-y: auto; background: var(--panel); }
  .wide .fitting { border-left: 1px solid var(--stroke); }
  .dress:not(.wide) .fitting { grid-row: 1; border-bottom: 1px solid var(--stroke); flex-direction: row; align-items: center; max-height: 44vh; }
  .mirror { display: grid; place-items: end center; padding: 26px var(--gutter) 18px; border-bottom: 1px solid var(--divider);
    background: radial-gradient(ellipse 70% 60% at 50% 70%, color-mix(in oklab, var(--accent) 9%, transparent), transparent); }
  .dress:not(.wide) .mirror { padding: 14px 8px 10px 16px; border-bottom: 0; flex: none; }
  .checkout { display: flex; flex-direction: column; gap: 9px; padding: 16px var(--gutter) 20px; min-width: 0; flex: 1; }
  .dress:not(.wide) .checkout { padding: 12px 16px 12px 8px; }
  .change { display: flex; align-items: center; gap: 10px; font-size: 13px; min-width: 0; }
  .slot { width: 52px; flex: none; color: var(--dim); font-size: 12px; }
  .grow { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .muted { color: var(--dim); font-size: 12px; font-variant-numeric: tabular-nums; }
  .hint, .done { margin: 0; font-size: 12.5px; color: var(--dim); line-height: 1.45; }
  .done { color: var(--accent); }
  .buttons { display: flex; gap: 8px; margin-top: 4px; }
  .buttons .primary { flex: 1; min-width: 0; min-height: 38px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .checkout small { text-align: center; color: var(--dim); font-size: 11.5px; }
  /* Pay with: two halves split by a hairline, the chosen one underlined like a tab. */
  .pay { display: grid; grid-template-columns: 1fr 1fr; margin: 6px calc(var(--gutter) * -1) 0; border-block: 1px solid var(--divider); }
  .dress:not(.wide) .pay { margin-inline: -8px -16px; }
  .pay button { display: flex; align-items: center; gap: 9px; padding: 11px 14px 11px var(--gutter); text-align: left; color: var(--quiet); min-width: 0;
    box-shadow: inset 0 -2px 0 transparent; }
  .pay button + button { border-left: 1px solid var(--divider); }
  .pay button:hover { background: color-mix(in oklab, var(--surface) 55%, transparent); }
  .pay button[aria-checked=true] { color: var(--ink); background: color-mix(in oklab, var(--accent) 7%, transparent); box-shadow: inset 0 -2px 0 var(--accent); }
  .pay span { display: grid; min-width: 0; }
  .pay b { font-size: 14px; font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .pay small { font-size: 11.5px; color: var(--dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; text-align: left; }
  .pay small.off { color: var(--quiet); opacity: .75; }
  @media (max-width: 520px) {
    .grid { grid-template-columns: repeat(3, minmax(0, 1fr)); }
    .cell { padding-left: 10px; }
  }
</style>
