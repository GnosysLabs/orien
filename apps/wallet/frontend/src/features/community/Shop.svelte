<script lang="ts">
  // The Rays shop. Everything can be tried on first: pick items across the
  // tabs and the preview shows them together on your post, a chat message
  // and your mini profile. Only a click tries an item on (hovering doesn't);
  // it stays on until another is picked or it's clicked again. Buying wears
  // them; owned items wear for free. Items cost Rays, or the same number in
  // ORN paid from a verified wallet (ShopPay); earned Rays are the better deal.
  import Gift from '@lucide/svelte/icons/gift';
  import X from '@lucide/svelte/icons/x';
  import Ray from '../../components/Ray.svelte';
  import Mark from '../../components/Mark.svelte';
  import { ornText } from '../../components/format.ts';
  import { display } from '../../preferences.svelte.ts';
  import { problem, type Person, type ShopOrder, type Slot } from '../../services/community.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Picture from '../messages/Picture.svelte';
  import Emblem from '../looks/Emblem.svelte';
  import Sample from '../looks/Sample.svelte';
  import Effect from '../looks/Effect.svelte';
  import Rain from '../looks/Rain.svelte';
  import Sign from '../looks/Sign.svelte';
  import { bubbleOf, byId, effectOf, emblemOf, items, named, slotName, slots, tabs, wear, type Item } from '../looks/looks.ts';
  import { feed } from './feed.svelte.ts';
  import { chime } from './rewards.ts';
  import ShopPay from './ShopPay.svelte';
  import { ornIssue } from './shopPay.ts';

  let { narrow = false }: { narrow?: boolean } = $props();
  const f = feed();
  const { t, settings } = display();
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));

  let tab = $state('All');
  // What is being tried on, by slot: an item, or null for nothing there.
  let trying = $state<Partial<Record<Slot, string | null>>>({});
  let asking = $state(false);
  let name = $state('');
  let finding = $state(false);
  let notFound = $state('');
  let party = $state(0);
  // Rays or ORN; unpicked, Rays unless they fall short and ORN can pay.
  let method = $state<'rays' | 'orn' | null>(null);
  // The ORN payment being reviewed: the items, and owned ones to put on after.
  let paying = $state<{ items: (Item & { price: number })[]; gift?: Person; wearing: [Slot, string | null][] }>();

  const shop = $derived(f.shop);
  const gift = $derived(f.shopping?.gift);
  const sold = $derived(new Map(shop?.items.map(i => [i.id, i]) ?? []));
  // The desktop app hands whole-unit fields over as text, so prices are read as numbers here.
  const priceOf = (id: string) => Number(sold.get(id)?.price ?? 0);
  // Only what the server sells and this app can draw.
  const catalog = $derived(items.filter(i => sold.has(i.id)).map(i => ({ ...i, price: priceOf(i.id) })));
  const shown = $derived(tab === 'All' ? catalog : catalog.filter(i => tabs.find(t => t.label === tab)?.slots.includes(i.slot)));
  const groups = $derived(shown.reduce((list, item) => {
    const last = list[list.length - 1];
    if (last?.slot === item.slot && last.group === item.group) last.items.push(item);
    else list.push({ slot: item.slot, group: item.group, items: [item] });
    return list;
  }, [] as { slot: Slot; group: string; items: Item[] }[]));
  // A group's price, or its range when its items cost different amounts.
  function priced(group: { items: Item[] }) {
    const prices = group.items.map(i => i.price), low = Math.min(...prices), high = Math.max(...prices);
    return (low === high ? low : `${low} to ${high}`) + ' Rays';
  }

  // The board doesn't carry your banner, so the preview reads it from your profile.
  let banner = $state<string | null>(null);
  $effect(() => {
    const you = f.you?.name;
    if (!you) return;
    let live = true;
    f.call({ kind: 'profile', name: you }).then(p => { if (live) banner = p.account.banner ?? null; }, () => {});
    return () => { live = false; };
  });
  // What the gift's receiver already has: those can't be given again.
  let theirs = $state(new Set<string>());
  async function loadTheirs(to: Person) {
    try {
      const { owned } = await f.call({ kind: 'gift_for', id: to.id });
      if (f.shopping?.gift?.id === to.id) theirs = new Set(owned);
    } catch { /* An older server can't say; the server still refuses a repeat. */ }
  }
  $effect(() => {
    const to = gift;
    theirs = new Set();
    if (to) void loadTheirs(to);
  });

  const who = $derived(gift ?? (f.you ? { ...f.you, banner } : undefined));
  const base = $derived(gift ? gift.look ?? null : shop?.worn ?? null);
  const look = $derived(wear(base, trying));
  const owns = (id: string) => gift ? theirs.has(id) : !!sold.get(id)?.owned;
  const changes = $derived(slots
    .filter(slot => slot in trying && (look[slot] ?? null) !== (base?.[slot] ?? null))
    .map(slot => ({ slot, id: look[slot] ?? null })));
  const buying = $derived(changes.filter(c => c.id && !owns(c.id)).map(c => c.id!));
  const cost = $derived(shop?.free ? 0 : buying.reduce((sum, id) => sum + priceOf(id), 0));
  const short = $derived(Math.max(0, Math.ceil(cost - (shop?.balance ?? 0))));
  const blocked = $derived(!!shop && !shop.free && !shop.eligible && buying.length > 0);
  // Paying in ORN from the wallet open now: one ORN per Ray of the price.
  const wallet = $derived(f.actions.tip?.());
  const ornOff = $derived(ornIssue(shop, wallet, cost));
  const payWith = $derived(method ?? ((short || blocked) && !ornOff ? 'orn' : 'rays'));
  const choosing = $derived(!!shop && !shop.free && buying.length > 0);

  function pick(item: Item) {
    const now = look[item.slot] ?? null;
    if (now === item.id) {
      // Clicking what's on: back to what was worn, or off when that was it.
      if ((base?.[item.slot] ?? null) === item.id && !gift) trying[item.slot] = null;
      else delete trying[item.slot];
    } else trying[item.slot] = item.id;
  }
  function status(item: Item) {
    if (gift) return theirs.has(item.id) ? 'They have this' : item.price + ' Rays';
    const owned = sold.get(item.id);
    if ((base?.[item.slot] ?? null) === item.id) return 'Wearing';
    if (owned?.gift_from) return 'Gift from ' + owned.gift_from;
    if (shop?.free) return 'Free';
    return owned?.owned ? 'Owned' : item.price + ' Rays';
  }

  async function confirm() {
    if (!shop || f.pending.shop || paying) return;
    const items = buying, wearing = changes.filter(c => !c.id || owns(c.id)).map(c => [c.slot, c.id] as [Slot, string | null]);
    // A gift sent is theirs now, so trying again sends only the rest.
    const to = gift;
    if (items.length && payWith === 'orn') {
      if (ornOff) return;
      paying = { items: catalog.filter(i => items.includes(i.id)), gift: to, wearing };
      return;
    }
    if (items.length && !(await f.buy(items, to, id => { if (to) theirs = new Set([...theirs, id]); }))) {
      if (to) void loadTheirs(to);
      return;
    }
    if (!gift && wearing.length && !(await f.wear(wearing))) return;
    trying = {};
    if (items.length) {
      party++;
      chime(f.sound);
      f.toast(gift ? `Sent to ${gift.name}.` : items.length === 1 ? `${byId.get(items[0]!)?.label} is yours.` : 'They’re yours.');
    } else f.toast(wearing.every(([, id]) => !id) ? 'Taken off.' : 'Wearing them now.');
  }

  /** An ORN order the network has shown paid: what it gave, and any ORN on its way back. */
  async function paidInOrn(order: ShopOrder, plan: NonNullable<typeof paying>) {
    if (paying === plan) paying = undefined;
    const to = plan.gift;
    if (to && gift?.id === to.id) theirs = new Set([...theirs, ...order.given]);
    if (order.status !== 'done') {
      f.toast(`That couldn’t be given, so ${order.refund?.orn ?? 'its'} ORN is on its way back to your wallet.`);
      if (to) void loadTheirs(to);
      return;
    }
    if (!to && plan.wearing.length) await f.wear(plan.wearing);
    trying = {};
    party++;
    chime(f.sound);
    const missed = plan.items.length - order.given.length;
    if (order.refund) f.toast(`${missed === 1 ? 'One item' : missed + ' items'} couldn’t be given, so ${order.refund.orn} ORN is on its way back.`);
    else f.toast(to ? `Sent to ${to.name}.` : order.given.length === 1 ? `${byId.get(order.given[0]!)?.label} is yours.` : 'They’re yours.');
  }

  async function find() {
    const wanted = name.trim().replace(/^@/, '');
    if (!wanted || finding) return;
    finding = true;
    notFound = '';
    try {
      const profile = await f.call({ kind: 'profile', name: wanted });
      if (profile.account.id === f.you?.id) notFound = 'That’s you. Pick items without a gift to buy them for yourself.';
      else { f.shopping = { gift: profile.account as Person }; trying = {}; asking = false; name = ''; }
    } catch (e) {
      notFound = e === 'not-found' ? `Nobody is called ${wanted}.` : problem(e);
    } finally { finding = false; }
  }
  function stopGift() { f.shopping = {}; trying = {}; }
</script>

<div class="shop" class:narrow>
  <main>
    <div class="band">
      <div class="balance">
        <Ray size={28}/>
        {#if shop}
          <div>
            <strong>{shop.free ? 'Everything is yours' : numbers.format(shop.balance) + ' Rays'}</strong>
            <small>{shop.free ? 'Wear anything, and gift it for free.'
              : shop.on_hold ? `ready to spend · ${numbers.format(shop.on_hold)} more on hold` : 'ready to spend'}</small>
          </div>
        {:else}
          <div><strong>Rays shop</strong><small>{f.shopIssue || t('Loading…')}</small></div>
        {/if}
      </div>
      {#if shop && !shop.free && wallet}
        <!-- The same items for ORN, one per Ray, from the wallet open now. -->
        <div class="balance orn">
          <Mark size={22}/>
          <div>
            <strong>{settings.hidden || !wallet.balance ? 'ORN' : ornText(wallet.balance) + ' ORN'}</strong>
            <small>in {wallet.name || 'this wallet'} · 1 ORN per Ray</small>
          </div>
        </div>
      {/if}
      <div class="grow"></div>
      {#if gift}
        <div class="for">
          <Gift size={15}/><span>For</span>
          <Avatar name={gift.name} file={gift.picture} look={gift.look} load={f.picture} size={24}/>
          <strong use:named={gift.look}>{gift.name}</strong>
          <button class="icon" aria-label="Stop gifting" title="Stop gifting" onclick={stopGift}><X size={14}/></button>
        </div>
      {:else if asking}
        <form class="ask" onsubmit={e => { e.preventDefault(); void find(); }}>
          <!-- svelte-ignore a11y_autofocus (Opened on purpose to type a name.) -->
          <input class="field" bind:value={name} placeholder="Their name" aria-label="Who the gift is for" autofocus maxlength="30"/>
          <button class="action tiny" disabled={!name.trim() || finding}>{finding ? t('Loading…') : 'Next'}</button>
          <button type="button" class="icon" aria-label={t('Cancel')} onclick={() => { asking = false; notFound = ''; }}><X size={14}/></button>
        </form>
      {:else}
        <button class="action tiny gifting" onclick={() => asking = true}><Gift size={14}/>Gift to someone</button>
      {/if}
    </div>
    {#if notFound}<div class="notice" role="alert">{notFound}</div>{/if}
    {#if f.shopIssue && !shop}
      <div class="notice" role="alert">{f.shopIssue}<button class="action" onclick={() => f.loadShop()}>{t('Try again')}</button></div>
    {/if}
    <div class="tabs" role="tablist">
      {#each ['All', ...tabs.map(t => t.label)] as label}
        <button role="tab" aria-selected={tab === label} onclick={() => tab = label}>{label}</button>
      {/each}
    </div>
    {#each groups as group (group.slot + group.group)}
      <h3 class="head">
        <span>{tab === 'All' || tab === 'Names' ? slotName[group.slot] + ' · ' : ''}{group.group}</span>
        <small>{shop?.free ? 'Free' : priced(group)}</small>
      </h3>
      <div class="grid">
        {#each group.items as item (item.id)}
          {@const on = (look[item.slot] ?? null) === item.id}
          <button class="cell" data-id={item.id} aria-pressed={on} onclick={() => pick(item)}>
            <span class="sample">
              {#if who}<Sample {item} name={who.name} picture={who.picture} load={f.picture} size={48}/>{/if}
            </span>
            <span class="label">{item.label}</span>
            {#if item.dates}<span class="state">{item.dates}</span>{/if}
            <span class="state" class:have={owns(item.id) || (!gift && shop?.free)}>{status(item)}</span>
          </button>
        {/each}
      </div>
    {/each}
  </main>

  <aside>
    {#if who}
      {@const bubble = bubbleOf(look)}
      {@const sign = emblemOf(look)}
      {@const effect = effectOf(look)}
      <div class="title">
        <h3>{gift ? 'On ' + gift.name : 'Trying on'}</h3>
        <div class="grow"></div>
        {#if changes.length}<button class="link" onclick={() => trying = {}}>Reset</button>{/if}
        {#if !gift && Object.values(base ?? {}).some(Boolean)}
          <button class="link" onclick={() => trying = Object.fromEntries(slots.map(slot => [slot, null]))}>Take all off</button>
        {/if}
      </div>
      {#key party}
        <div class="stage" class:party={party > 0}>
          <section class="post">
            <div class="line">
              <Avatar name={who.name} file={who.picture} {look} load={f.picture} size={35}/>
              <span class="name signed"><span class="crop" use:named={look}>{who.name}</span><Sign {look} size={16}/></span>
              <time class="muted">now</time>
            </div>
            <p>Seven days of mining without missing a checkpoint. ☀️</p>
          </section>
          <section class="chat">
            <Avatar name={who.name} file={who.picture} {look} load={f.picture} size={28}/>
            <div>
              <div class="byline"><span use:named={look}>{who.name}</span><Sign {look}/></div>
              <div class="bubble {bubble?.class ?? ''}" style={bubble?.style}>{#if bubble?.rain}<Rain cell={10} under/>{/if}gm everyone, look what I found in the shop</div>
            </div>
          </section>
          <section class="mini">
            {#if effect}<Effect item={effect}/>{/if}
            <div class="cover">{#if who.banner}<Picture file={who.banner} load={f.picture}/>{/if}</div>
            <div class="face look-seat"><Avatar name={who.name} file={who.picture} {look} load={f.picture} size={58}/></div>
            <h2><span use:named={look}>{who.name}</span>{#if sign}<Emblem item={sign} size={20}/>{/if}</h2>
            {#if sign}<small>{sign.label}{sign.dates ? ' · ' + sign.dates : ''}</small>{/if}
          </section>
          {#if party}<div class="burst" aria-hidden="true">{#each Array(10) as _, i}<i style:--a="{i * 36}deg"><Ray size={14}/></i>{/each}</div>{/if}
        </div>
      {/key}
      <div class="checkout">
        {#each changes as change (change.slot)}
          {@const item = change.id ? byId.get(change.id) : undefined}
          <div class="change">
            <span class="slot">{slotName[change.slot]}</span>
            <span class="grow crop">{item?.label ?? 'Nothing'}</span>
            <span class="muted">{!item ? 'Take off' : owns(item.id) ? (gift ? 'They have this' : 'Owned') : shop?.free ? 'Free' : priceOf(item.id) + (payWith === 'orn' ? ' ORN' : ' Rays')}</span>
          </div>
        {:else}
          <p class="hint">{gift ? `Pick something for ${gift.name}. It’s theirs to wear when they like.` : 'Pick items to try them on together. Nothing is bought until you say so.'}{shop && !shop.free ? ' Pay with Rays or ORN.' : ''}</p>
        {/each}
        {#if choosing && shop}
          <div class="pay" role="radiogroup" aria-label="Pay with">
            <button role="radio" aria-checked={payWith === 'rays'} onclick={() => method = 'rays'}>
              <Ray size={18}/>
              <span><b>{numbers.format(cost)} Rays</b><small class:off={blocked || !!short}>{blocked ? 'Can’t use Rays now' : short ? `${short} more needed` : `${numbers.format(shop.balance)} ready`}</small></span>
            </button>
            <button role="radio" aria-checked={payWith === 'orn'} onclick={() => method = 'orn'}>
              <Mark size={18}/>
              <span><b>{numbers.format(cost)} ORN</b><small class:off={!!ornOff}>{ornOff ? 'Not available' : 'from ' + (wallet?.name || 'this wallet')}</small></span>
            </button>
          </div>
        {/if}
        {#if choosing && payWith === 'orn'}
          {#if ornOff}<p class="hint" role="alert">{ornOff}</p>{/if}
        {:else if blocked}
          <p class="hint" role="alert">{f.rays?.reason ? 'To shop: ' + f.rays.reason + '.' : 'Your account can’t shop right now.'}</p>
        {:else if short && buying.length}
          <p class="hint" role="alert">You need {short} more ready Rays.{shop?.on_hold ? ' New Rays are ready 3 days after you earn them.' : ''}{ornOff ? '' : ' Or pay with ORN.'}</p>
        {/if}
        {#if changes.length && (!gift || buying.length)}
          {@const unit = choosing && payWith === 'orn' ? 'ORN' : 'Rays'}
          <button class="action primary" disabled={!shop || f.pending.shop || !!paying || (unit === 'ORN' ? !!ornOff : !!short || blocked)} onclick={confirm}>
            {#if f.pending.shop}{t('Loading…')}
            {:else if gift}Send as a gift · {shop?.free ? 'Free' : `${numbers.format(cost)} ${unit}`}
            {:else if buying.length}{shop?.free ? 'Wear these' : `Buy and wear · ${numbers.format(cost)} ${unit}`}
            {:else if changes.every(c => !c.id)}Take off
            {:else}Wear these{/if}
          </button>
        {/if}
        {#if choosing && payWith === 'orn'}
          {#if !ornOff}<small>Plus the network fee. Rays you earn are the better deal.</small>{/if}
        {:else if !gift && buying.length && !shop?.free && !short}
          <small>{numbers.format((shop?.balance ?? 0) - cost)} Rays left after. Items are yours for good.</small>
        {/if}
      </div>
    {/if}
  </aside>
</div>

{#if paying}
  {@const plan = paying}
  <ShopPay items={plan.items} gift={plan.gift} close={() => { if (paying === plan) paying = undefined; }} done={order => paidInOrn(order, plan)}/>
{/if}

<style>
  .shop { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) clamp(300px, 28vw, 380px); }
  .narrow { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
  main, aside { overflow-y: auto; overscroll-behavior: contain; min-width: 0; }
  /* Lines run edge to edge; text keeps the gutter. */
  main { --gutter: 26px; padding: 0 var(--gutter) 48px; }
  aside { --gutter: 22px; padding: 0 var(--gutter) 24px; border-left: 1px solid var(--stroke); background: var(--panel); display: flex; flex-direction: column; }
  .narrow aside { grid-row: 1; border-left: 0; border-bottom: 1px solid var(--stroke); max-height: 46vh; }
  .narrow main { grid-row: 2; }
  .band, .tabs, .head, .grid, .stage section, .checkout, .title {
    margin-inline: calc(var(--gutter) * -1); padding-inline: var(--gutter);
  }
  .band { display: flex; align-items: center; gap: 12px; min-height: 76px; padding-block: 14px; border-bottom: 1px solid var(--stroke);
    background: radial-gradient(ellipse 60% 170% at 0 0, #ffbd5014, transparent); flex-wrap: wrap; }
  .balance { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .balance strong { display: block; font-size: 21px; font-weight: 600; letter-spacing: -.035em; }
  .balance small { display: block; margin-top: 1px; }
  /* A hairline from the band's top to its bottom between the two balances. */
  .balance.orn { align-self: stretch; margin-block: -14px; padding: 14px 4px 14px 20px; border-left: 1px solid var(--divider); }
  .balance.orn strong { font-size: 17px; }
  .for, .ask { display: flex; align-items: center; gap: 8px; font-size: 13px; }
  .for > span { color: var(--dim); }
  .ask .field { width: 160px; padding: 5px 9px; }
  .gifting { gap: 6px; }
  .tabs { display: flex; gap: 18px; border-bottom: 1px solid var(--stroke); position: sticky; top: 0; z-index: 2; background: var(--background); }
  .tabs button { padding: 14px 2px 12px; font-weight: 520; font-size: 13px; color: var(--dim); border-bottom: 2px solid transparent; }
  .tabs button[aria-selected=true] { color: var(--ink); border-color: var(--accent); }
  .head { display: flex; align-items: baseline; justify-content: space-between; padding-block: 20px 9px; font-size: 12px; font-weight: 560;
    color: var(--quiet); border-bottom: 1px solid var(--divider); text-transform: none; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(148px, 1fr)); padding-inline: 0; overflow: hidden; }
  /* Shared hairlines like a table: each cell draws its right and bottom rule. */
  .cell { position: relative; display: flex; flex-direction: column; align-items: flex-start; gap: 3px; min-width: 0; text-align: left;
    padding: 14px 12px 13px var(--gutter); border-right: 1px solid var(--divider); border-bottom: 1px solid var(--divider); margin: 0 -1px -1px 0; }
  .cell:hover { background: color-mix(in oklab, var(--surface) 55%, transparent); }
  .cell[aria-pressed=true] { background: color-mix(in oklab, var(--accent) 7%, transparent); box-shadow: inset 0 -2px 0 var(--accent); }
  .sample { height: 64px; width: 100%; display: flex; align-items: center; margin-bottom: 4px; min-width: 0; }
  .label { font-size: 13px; font-weight: 550; color: var(--ink); }
  .state { font-size: 11.5px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .state.have { color: var(--accent); }
  .title { display: flex; align-items: center; gap: 12px; padding-block: 18px 12px; border-bottom: 1px solid var(--divider); }
  .title .link { font-size: 12px; }
  .stage { position: relative; }
  .stage section { padding-block: 16px; border-bottom: 1px solid var(--divider); }
  .post .line { display: flex; align-items: center; gap: 9px; }
  .post .name { font-size: 13.5px; font-weight: 550; }
  .signed { display: inline-flex; align-items: center; min-width: 0; }
  .post p { margin: 6px 0 0 44px; font-size: 13.5px; line-height: 1.45; }
  .chat { display: flex; gap: 9px; align-items: flex-start; }
  .chat > div { min-width: 0; }
  .byline { font-size: 12px; font-weight: 550; color: var(--quiet); margin: 0 0 5px 3px; width: fit-content; }
  .bubble { width: fit-content; max-width: 100%; background: var(--surface); border-radius: 5px 15px 15px; padding: 10px 13px; font-size: 13.5px; }
  /* The skin being tried on wins over the plain bubble, as it does in chats. */
  .bubble:global(.look-bubble) { background: var(--skin); box-shadow: var(--skin-edge, none); }
  .mini { position: relative; padding-top: 0 !important; }
  .cover { height: 70px; margin-inline: calc(var(--gutter) * -1); overflow: hidden; background: linear-gradient(135deg, var(--selected), var(--panel)); }
  .face { margin-top: -29px; width: fit-content; border-radius: 50%; box-shadow: 0 0 0 4px var(--panel); line-height: 0; }
  .mini h2 { display: flex; align-items: center; gap: 7px; margin-top: 8px; font-size: 17px; }
  .mini small { display: block; margin-top: 3px; }
  .checkout { display: flex; flex-direction: column; gap: 9px; padding-block: 16px 4px; margin-top: auto; }
  .narrow .checkout { margin-top: 0; }
  .change { display: flex; align-items: center; gap: 10px; font-size: 13px; min-width: 0; }
  .slot { width: 78px; flex: none; color: var(--dim); font-size: 12px; }
  .hint { margin: 0; font-size: 12.5px; color: var(--dim); line-height: 1.45; }
  .checkout .primary { margin-top: 4px; min-height: 38px; }
  /* Pay with: two halves split by a hairline, the chosen one underlined like a tab. */
  .pay { display: grid; grid-template-columns: 1fr 1fr; margin: 6px calc(var(--gutter) * -1) 0; border-block: 1px solid var(--divider); }
  .pay button { display: flex; align-items: center; gap: 10px; padding: 11px var(--gutter); text-align: left; color: var(--quiet);
    box-shadow: inset 0 -2px 0 transparent; min-width: 0; }
  .pay button + button { border-left: 1px solid var(--divider); }
  .pay button:hover { background: color-mix(in oklab, var(--surface) 55%, transparent); }
  .pay button[aria-checked=true] { color: var(--ink); background: color-mix(in oklab, var(--accent) 7%, transparent); box-shadow: inset 0 -2px 0 var(--accent); }
  .pay span { display: grid; min-width: 0; }
  .pay b { font-size: 14px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .pay small { font-size: 11.5px; color: var(--dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .pay small.off { color: var(--quiet); opacity: .75; }
  .checkout small { text-align: center; }
  /* The purchase moment: a ring of Rays bursting from the preview. */
  .burst { position: absolute; left: 50%; top: 40%; pointer-events: none; }
  .burst i { position: absolute; left: -7px; top: -7px; animation: burst 1.1s cubic-bezier(.2,.7,.3,1) forwards; }
  @keyframes burst {
    from { transform: rotate(var(--a)) translateY(0) scale(.4); opacity: 1; }
    to { transform: rotate(var(--a)) translateY(-120px) scale(1.15) rotate(180deg); opacity: 0; }
  }
  .party section { animation: glow 1.2s ease-out; }
  @keyframes glow { from { background: #ffbd501f; } }
  @media (prefers-reduced-motion: reduce) { .burst { display: none; } .party section { animation: none; } }
  @media (max-width: 740px) {
    main { --gutter: 15px; }
    .grid { grid-template-columns: repeat(auto-fill, minmax(128px, 1fr)); }
  }
</style>
