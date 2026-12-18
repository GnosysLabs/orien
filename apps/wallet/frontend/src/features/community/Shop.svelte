<script lang="ts">
  // The Rays shop. Everything can be tried on first: pick items across the
  // tabs and the preview shows them together on your post, a chat message
  // and your mini profile. Only a click tries an item on (hovering doesn't);
  // it stays on until another is picked or it's clicked again. Buying wears
  // them; owned items wear for free. Items cost Rays, or the same number in
  // ORN paid from a verified wallet (ShopPay); earned Rays are the better deal.
  // Owned gathers what's yours by slot, with a plain choice first to take one off.
  // Outfits are worn by your Orien (the pet), so trying them on shows it
  // instead of you; without one yet, a sample Orien wears them. Skins are for
  // the lucky wheel you spin and the red envelopes you send, so trying them on
  // shows those instead.
  // Send effects are kept, not worn: picking one plays it over the preview,
  // starting from its message, and one you don't have yet goes in the basket.
  // Owned ones say they are yours; nothing is put on or taken off for them.
  // A sticker pack is kept too: picking it shows its eight stickers of your
  // own Orien (a sample one without), and it's bought, never put on.
  import Gift from '@lucide/svelte/icons/gift';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import X from '@lucide/svelte/icons/x';
  import Maximize from '@lucide/svelte/icons/maximize-2';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Ray from '../../components/Ray.svelte';
  import Mark from '../../components/Mark.svelte';
  import { ornText } from '../../components/format.ts';
  import { display } from '../../preferences.svelte.ts';
  import { problem, type Face, type Person, type ShopOrder, type Slot } from '../../services/community.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Name from '../looks/Name.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import Picture from '../messages/Picture.svelte';
  import Emblem from '../looks/Emblem.svelte';
  import Sample from '../looks/Sample.svelte';
  import Effect from '../looks/Effect.svelte';
  import Rain from '../looks/Rain.svelte';
  import Sign from '../looks/Sign.svelte';
  import { bubbleOf, byId, effectOf, emblemOf, envelopeOf, items, kept, named, signDates, slotName, tabs, wear, wheelOf, type Item } from '../looks/looks.ts';
  import { playSendEffect } from '../looks/sendEffects.ts';
  import { wheelSkin } from '../looks/skins.ts';
  import Envelope from '../messages/Envelope.svelte';
  import type { Envelope as Sent } from '../../services/messages.ts';
  import { feed } from './feed.svelte.ts';
  import { chime } from './rewards.ts';
  import ShopPay from './ShopPay.svelte';
  import { ornIssue } from './shopPay.ts';
  import Orien from '../pets/Orien.svelte';
  import { level } from '../pets/orien.ts';
  import { isOutfitSlot, outfitOf, SAMPLE_ORIEN } from '../pets/outfits.ts';
  import Sticker from '../pets/Sticker.svelte';
  import { MOOD_NAME, MOODS, PACK, type StickerMood } from '../pets/stickers.ts';
  import type { Label } from '../../labels.ts';
  import { haptic, phone } from '../../platform.ts';
  import { tick, untrack } from 'svelte';

  // `outfits` off: an app without Oriens (the 1.x iPhone app) sells none.
  // `startTab` opens on that tab, such as 'Send effects' from a chat's effect picker.
  let { narrow = false, phoneLayout = phone, outfits = true, startTab }: {
    narrow?: boolean; phoneLayout?: boolean; outfits?: boolean; startTab?: string;
  } = $props();
  const f = feed();
  const { t, tr, format, join, lookName, settings } = display();
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));
  // The sample post's time, written as a real post's is.
  const now = $derived(new Intl.RelativeTimeFormat(settings.language, { numeric: 'auto', style: 'short' }).format(0, 'second'));

  const OWNED = 'Owned', OUTFITS = 'Outfits', SENDING = 'Send effects', SKINS = 'Skins', STICKERS = 'Stickers';
  const isSkin = (slot?: Slot) => !!slot && !!tabs.find(t => t.label === SKINS)?.slots.includes(slot);
  // iPhone: the preview stays pinned above the catalogue, a buy bar sits
  // below it, and the full preview and checkout open as a sheet.
  let scroller = $state<HTMLElement>();
  let sheet = $state(false);
  function go(label: string) {
    // Opening Stickers picks its pack, the one thing there, so its stickers and price show at once.
    if (label === STICKERS) untrack(showPack);
    if (tab === label) return;
    tab = label;
    haptic('select');
    void tick().then(() => scroller?.scrollTo({ top: 0 }));
  }
  let tab = $state(untrack(() => startTab) || 'All');
  // Asked for again while open (from another chat's picker): go there.
  $effect(() => {
    const asked = startTab;
    if (asked) untrack(() => go(asked));
  });
  function showPack() {
    lastSlot = 'stickers';
    if (!keeping.includes(PACK)) keeping = [...keeping, PACK];
  }
  // A tab chosen from elsewhere is scrolled into the row's sight (the iPhone's row scrolls sideways).
  function seen(node: HTMLElement, on: boolean) {
    const show = (on: boolean) => {
      const row = node.parentElement;
      if (!on || !row) return;
      const r = node.getBoundingClientRect(), p = row.getBoundingClientRect();
      if (r.left < p.left || r.right > p.right) row.scrollLeft += r.left - p.left - (p.width - r.width) / 2;
    };
    show(on);
    return { update: show };
  }
  // What is being tried on, by slot: an item, or null for nothing there.
  let trying = $state<Partial<Record<Slot, string | null>>>({});
  let asking = $state(false);
  let name = $state('');
  let finding = $state(false);
  let notFound = $state('');
  // People whose names match what's typed, as the @ mention list finds them:
  // picking one (click, or arrows and Enter) makes them the gift's receiver.
  let matches = $state.raw<Face[]>([]);
  let chosen = $state(0);
  $effect(() => {
    const term = asking ? name.trim().replace(/^@/, '') : '';
    chosen = 0;
    if (term.length < 2) { matches = []; return; }
    let active = true;
    const timer = setTimeout(() => {
      void f.call({ kind: 'members', term }).then(found => {
        if (active) matches = found.members.filter(person => person.name !== f.you?.name).slice(0, 6);
      }).catch(() => { /* The full name can still be typed. */ });
    }, 150);
    return () => { active = false; clearTimeout(timer); };
  });
  function choose(person: Face) { name = person.name; matches = []; void find(); }
  function keys(event: KeyboardEvent) {
    if (!matches.length || event.isComposing) return;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') chosen = (chosen + (event.key === 'ArrowDown' ? 1 : -1) + matches.length) % matches.length;
    else if (event.key === 'Tab' && !event.shiftKey) name = matches[chosen]!.name;
    else if (event.key === 'Escape') matches = [];
    else return;
    event.preventDefault();
  }
  // Next (or Enter) takes the highlighted match unless the name typed is someone's exactly.
  function submit() {
    const typed = name.trim().replace(/^@/, '').toLowerCase();
    const match = matches.find(person => person.name.toLowerCase() === typed) ?? matches[chosen];
    if (match) choose(match); else void find();
  }
  let party = $state(0);
  // Send effects picked to buy (or give), and the last one played over the preview.
  let keeping = $state<string[]>([]);
  let played = $state<Item>();
  // Where an effect plays: over the preview (the whole shop on a phone), from its message.
  let side = $state<HTMLElement>();
  let root = $state<HTMLElement>();
  let stageBubble = $state<HTMLElement>();
  let stripBubble = $state<HTMLElement>();
  // Rays or ORN; unpicked, Rays unless they fall short and ORN can pay.
  let method = $state<'rays' | 'orn' | null>(null);
  // The ORN payment being reviewed: the items, and owned ones to put on after.
  let paying = $state<{ items: (Item & { price: number })[]; gift?: Person; wearing: [Slot, string | null][] }>();

  const shop = $derived(f.shop);
  const gift = $derived(f.shopping?.gift);
  const sold = $derived(new Map(shop?.items.map(i => [i.id, i]) ?? []));
  // The desktop app hands whole-unit fields over as text, so prices are read as numbers here.
  const priceOf = (id: string) => Number(sold.get(id)?.price ?? 0);
  // Outfits are for your own Orien, so they aren't given as gifts.
  const dressing = $derived(outfits && !gift);
  // Only what the server sells and this app can draw.
  const catalog = $derived(items.filter(i => sold.has(i.id) && (dressing || !isOutfitSlot(i.slot))).map(i => ({ ...i, price: priceOf(i.id) })));
  const sections = $derived(tabs.filter(tab => dressing || tab.label !== OUTFITS));
  // While gifting, Owned would mean theirs, so the tab steps aside until the gift is done.
  const view = $derived((gift && tab === OWNED) || (tab !== OWNED && !sections.some(s => s.label === tab)) ? 'All' : tab);
  const kinds = $derived(sections.flatMap(s => s.slots));
  const shown = $derived(view === 'All' ? catalog : catalog.filter(i => tabs.find(t => t.label === view)?.slots.includes(i.slot)));
  // Skins come a few to a group, so each skin slot is one row and its tiles name their group.
  const groups = $derived(shown.reduce((list, item) => {
    const group = isSkin(item.slot) ? '' : item.group;
    const last = list[list.length - 1];
    if (last?.slot === item.slot && last.group === group) last.items.push(item);
    else list.push({ slot: item.slot, group, items: [item] });
    return list;
  }, [] as { slot: Slot; group: string; items: Item[] }[]));
  // A group's price, or its range when its items cost different amounts.
  function priced(group: { items: Item[] }) {
    const prices = group.items.map(i => i.price), low = Math.min(...prices), high = Math.max(...prices);
    return low === high ? format('{0} Rays', low) : format('{0} to {1} Rays', low, high);
  }
  const itemName = (id: string) => lookName(byId.get(id)?.label ?? '');
  const dates = (item: Item) => signDates(item, settings.language, format);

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
  // What you wear, and what your Orien wears, together: one look by slot.
  const base = $derived(gift ? gift.look ?? null : shop ? { ...shop.worn, ...(outfits ? shop.outfit : null) } : null);
  const look = $derived(wear(base, trying));
  const owns = (id: string) => gift ? theirs.has(id) : !!sold.get(id)?.owned;
  // A send effect already yours (or theirs): the free accounts keep them all.
  const keeps = (id: string) => owns(id) || (!gift && !!shop?.free);
  // Owned, by slot. The free accounts own the whole shop, which the other tabs
  // already show, so for them Owned is what they're wearing now, and the send
  // effects, which are kept instead of worn.
  const mine = $derived(catalog.filter(i => kept(i.slot) ? !!sold.get(i.id)?.owned || !!shop?.free
    : shop?.free ? (base?.[i.slot] ?? null) === i.id : !!sold.get(i.id)?.owned));
  const wardrobe = $derived(kinds.map(slot => ({ slot, items: mine.filter(i => i.slot === slot) })).filter(s => s.items.length));
  const plain = $derived<Record<Slot, string>>({
    name: t('Default colour'), font: t('Default font'), size: t('Regular size'), frame: t('No frame'),
    bubble: t('Plain bubble'), emblem: t('No emblem'), effect: t('No effect'), send: t('No effect'),
    hat: t('No hat'), face: t('Nothing on its face'), neck: t('Nothing round its neck'), back: t('Nothing on its back'), aura: t('No aura'),
    // Nothing bought: the wheel and the envelope as they always were.
    wheel: lookName('Classic'), envelope: lookName('Classic'),
    // Never shown: a sticker pack has no plain choice, as nothing is worn.
    stickers: lookName('Stickers'),
  });
  // The preview shows your Orien in Outfits, and in All or Owned once an outfit was the last thing picked.
  let lastSlot = $state<Slot>();
  const onOrien = $derived(dressing && (view === OUTFITS || (view === 'All' || view === OWNED) && !!lastSlot && isOutfitSlot(lastSlot)));
  // And the wheel and envelope in Skins, or in All or Owned once a skin was the last thing picked.
  const onSkins = $derived(!onOrien && (view === SKINS || (view === 'All' || view === OWNED) && isSkin(lastSlot)));
  const pet = $derived(shop?.orien ? { seed: Number(shop.orien.seed), stage: level(shop.orien.stage), name: shop.orien.name } : null);
  // The envelope skin tried on, as one sent to a chat: a sample from you (or the gift's receiver).
  const envelope = $derived<Sent | undefined>(who && { id: 0, sender: { id: who.id, name: who.name, picture: who.picture, look },
    orn: '8880000000', shares: 5, left: 3, state: 'open', expires: 0, mine: null, yours: false, claims: [] });
  // Stickers show your Orien in what it wears now (a gift's, an Orien of theirs the shop can't show).
  const stickerFace = $derived(!gift && pet ? { ...pet, outfit: outfitOf(shop?.outfit) } : null);
  const sample = (slot: Slot) => isOutfitSlot(slot) ? pet : slot === 'stickers' ? stickerFace : undefined;
  // The preview shows the pack's stickers in Stickers, and in All or Owned once a pack was the last thing picked.
  const onStickers = $derived(view === STICKERS || (view === 'All' || view === OWNED) && lastSlot === 'stickers');
  const packItem = $derived(byId.get(PACK));
  const packOwned = $derived(keeps(PACK));
  const mood = (m: StickerMood) => t(MOOD_NAME[m] as Label);
  const stickerHint = $derived(gift ? t('Shown on a sample Orien. Their stickers will be of their own Orien.')
    : !pet ? t('Adopt an Orien to use stickers: they’re of your own Orien.')
    : packOwned ? t('Yours for good. Send them from + in any chat.')
    : t('Your Orien in eight moods, for any chat. Yours for good.'));
  const heading = $derived(onStickers && packItem ? lookName(packItem.label) : gift ? format('On {0}', gift.name) : t('Trying on'));
  const changes = $derived(kinds
    .filter(slot => slot in trying && (look[slot] ?? null) !== (base?.[slot] ?? null))
    .map(slot => ({ slot, id: look[slot] ?? null })));
  // Send effects to buy: kept, so they sit beside the changes instead of in them.
  const basket = $derived(keeping.filter(id => sold.has(id) && !keeps(id)));
  const buying = $derived([...changes.filter(c => c.id && !owns(c.id)).map(c => c.id!), ...basket]);
  const picked = $derived(changes.length + basket.length);
  // The Market sells the stickers only to someone with an Orien to draw them from.
  const orphan = $derived(!gift && !!shop && !shop.free && shop.orien === null && basket.includes(PACK));
  // Something is put on or taken off too, or the basket is only kept.
  const wearsToo = $derived(changes.length > 0);
  const cost = $derived(shop?.free ? 0 : buying.reduce((sum, id) => sum + priceOf(id), 0));
  const short = $derived(Math.max(0, Math.ceil(cost - (shop?.balance ?? 0))));
  const blocked = $derived(!!shop && !shop.free && !shop.eligible && buying.length > 0);
  // Paying in ORN from the wallet open now: one ORN per Ray of the price.
  const wallet = $derived(f.actions.tip?.());
  const ornOff = $derived(ornIssue(shop, wallet, cost));
  const payWith = $derived(method ?? ((short || blocked) && !ornOff ? 'orn' : 'rays'));
  const choosing = $derived(!!shop && !shop.free && buying.length > 0);
  const unit = $derived(choosing && payWith === 'orn' ? 'ORN' : 'Rays');
  const canAct = $derived(picked > 0 && (!gift || buying.length > 0));
  const locked = $derived(!shop || f.pending.shop || !!paying || orphan || (unit === 'ORN' ? !!ornOff : !!short || blocked));
  const label = $derived(f.pending.shop ? t('Loading…')
    : gift ? (shop?.free ? t('Send as a gift · Free') : format(unit === 'ORN' ? 'Send as a gift · {0} ORN' : 'Send as a gift · {0} Rays', numbers.format(cost)))
    : buying.length ? (shop?.free ? t('Wear these') : wearsToo
      ? format(unit === 'ORN' ? 'Buy and wear · {0} ORN' : 'Buy and wear · {0} Rays', numbers.format(cost))
      : format(unit === 'ORN' ? 'Buy · {0} ORN' : 'Buy · {0} Rays', numbers.format(cost)))
    : changes.every(c => !c.id) ? t('Take off') : t('Wear these'));
  // The buy bar's two lines: what is picked, and what it is paid from.
  const summary = $derived(picked !== 1 ? format('{0} items', picked) : changes[0] ? (changes[0].id ? itemName(changes[0].id) : plain[changes[0].slot])
    : itemName(basket[0]!));
  const paidFrom = $derived(!choosing || !shop ? [...new Set([...changes.map(c => c.slot), ...basket.map(id => byId.get(id)?.slot ?? 'send')])].map(slot => lookName(slotName[slot])).join(' · ')
    : blocked ? t('Can’t use Rays now')
    : payWith === 'orn' ? (ornOff ? t('Not available') : wallet?.name ? format('from {0}', wallet.name) : t('from this wallet'))
    : short ? format('{0} more needed', short) : format('{0} ready', numbers.format(shop.balance)));
  const paidBad = $derived(choosing && (blocked || (payWith === 'orn' ? !!ornOff : !!short)));

  /** Plays a send effect over the preview, from the message there (once the
   *  preview shows you again, if it was showing your Orien). */
  async function play(item: Item) {
    played = item;
    await tick();
    const host = phoneLayout ? root : side;
    const from = phoneLayout && !sheet ? stripBubble : stageBubble;
    if (item.send && host) await playSendEffect(item.send, host, from ?? null);
  }
  function reset() { trying = {}; keeping = []; played = undefined; }
  function pick(item: Item) {
    haptic('select');
    if (kept(item.slot)) {
      // Never tried on: it plays. One not yours yet goes in the basket, and out again.
      if (!keeps(item.id) && keeping.includes(item.id)) {
        keeping = keeping.filter(id => id !== item.id);
        if (played?.id === item.id) played = undefined;
        return;
      }
      if (!keeps(item.id)) keeping = [...keeping, item.id];
      lastSlot = item.slot;
      void play(item);
      return;
    }
    lastSlot = item.slot;
    const now = look[item.slot] ?? null;
    if (now === item.id) {
      // Clicking what's on: back to what was worn, or off when that was it.
      if ((base?.[item.slot] ?? null) === item.id && !gift) trying[item.slot] = null;
      else delete trying[item.slot];
    } else trying[item.slot] = item.id;
  }
  /** Owned's plain choice: nothing in that slot, or back to what's worn when clicked again. */
  function bare(slot: Slot) {
    haptic('select');
    lastSlot = slot;
    if (base?.[slot] && (look[slot] ?? null) !== null) trying[slot] = null;
    else delete trying[slot];
  }
  // Picked: a look being tried on, or a send effect in the basket or just played.
  const pressed = (item: Item) => kept(item.slot) ? keeping.includes(item.id) || played?.id === item.id : (look[item.slot] ?? null) === item.id;
  function status(item: Item) {
    if (gift) return theirs.has(item.id) ? t('They have this') : format('{0} Rays', item.price);
    const owned = sold.get(item.id);
    if (kept(item.slot)) return owned?.gift_from ? format('Gift from {0}', owned.gift_from)
      : owned?.owned || shop?.free ? t('Yours') : format('{0} Rays', item.price);
    if ((base?.[item.slot] ?? null) === item.id) return t('Wearing');
    if (owned?.gift_from) return format('Gift from {0}', owned.gift_from);
    if (shop?.free) return t('Free');
    return owned?.owned ? t('Owned') : format('{0} Rays', item.price);
  }

  async function confirm() {
    if (!shop || f.pending.shop || paying || orphan) return;
    const items = buying, wearing = changes.filter(c => !c.id || owns(c.id)).map(c => [c.slot, c.id] as [Slot, string | null]);
    // A gift sent is theirs now, so trying again sends only the rest.
    const to = gift;
    if (items.length && payWith === 'orn') {
      if (ornOff) return;
      sheet = false;
      paying = { items: catalog.filter(i => items.includes(i.id)), gift: to, wearing };
      return;
    }
    if (items.length && !(await f.buy(items, to, id => { if (to) theirs = new Set([...theirs, id]); }))) {
      if (to) void loadTheirs(to);
      return;
    }
    if (!gift && wearing.length && !(await f.wear(wearing))) return;
    trying = {};
    keeping = [];
    sheet = false;
    haptic('success');
    if (items.length) {
      party++;
      chime(f.sound);
      f.toast(gift ? format('Sent to {0}.', gift.name) : items.length === 1 ? format('{0} is yours.', itemName(items[0]!)) : t('They’re yours.'));
    } else f.toast(wearing.every(([, id]) => !id) ? t('Taken off.') : t('Wearing them now.'));
  }

  /** An ORN order the network has shown paid: what it gave, and any ORN on its way back. */
  async function paidInOrn(order: ShopOrder, plan: NonNullable<typeof paying>) {
    if (paying === plan) paying = undefined;
    const to = plan.gift;
    if (to && gift?.id === to.id) theirs = new Set([...theirs, ...order.given]);
    if (order.status !== 'done') {
      f.toast(order.refund?.orn ? format('That couldn’t be given, so {0} ORN is on its way back to your wallet.', order.refund.orn)
        : t('That couldn’t be given, so its ORN is on its way back to your wallet.'));
      if (to) void loadTheirs(to);
      return;
    }
    if (!to && plan.wearing.length) await f.wear(plan.wearing);
    trying = {};
    keeping = [];
    haptic('success');
    party++;
    chime(f.sound);
    const missed = plan.items.length - order.given.length;
    if (order.refund) {
      f.toast(missed === 1 ? format('One item couldn’t be given, so {0} ORN is on its way back.', order.refund.orn)
        : format('{0} items couldn’t be given, so {1} ORN is on its way back.', missed, order.refund.orn));
    } else f.toast(to ? format('Sent to {0}.', to.name) : order.given.length === 1 ? format('{0} is yours.', itemName(order.given[0]!)) : t('They’re yours.'));
  }

  async function find() {
    const wanted = name.trim().replace(/^@/, '');
    if (!wanted || finding) return;
    finding = true;
    notFound = '';
    try {
      const profile = await f.call({ kind: 'profile', name: wanted });
      if (profile.account.id === f.you?.id) notFound = t('That’s you. Pick items without a gift to buy them for yourself.');
      else { f.shopping = { gift: profile.account as Person }; reset(); asking = false; name = ''; }
    } catch (e) {
      notFound = e === 'not-found' ? format('Nobody is called {0}.', wanted) : tr(problem(e));
    } finally { finding = false; }
  }
  function stopGift() { f.shopping = {}; reset(); }
</script>

<!-- Matching people under the name field while choosing who a gift is for. -->
{#snippet suggestions()}
  {#if matches.length && !finding}
    <div class="matches" role="listbox" aria-label={t('Who the gift is for')}>
      {#each matches as person, i}
        <button type="button" class="match" role="option" aria-selected={chosen === i} class:active={chosen === i}
          onpointerdown={e => e.preventDefault()} onpointerenter={() => chosen = i} onclick={() => choose(person)}>
          <Avatar name={person.name} file={person.picture} look={lookOf(person)} load={f.picture} size={26}/>
          <Name name={person.name} look={lookOf(person)} sign={13}/>
        </button>
      {/each}
    </div>
  {/if}
{/snippet}

<!-- What you'd look like, as a post, a chat message and a mini profile. -->
{#snippet stage()}
  {#if onStickers}
    <!-- The pack: its eight stickers of your Orien in what it wears now, or of a sample one. -->
    {@const face = stickerFace ?? { seed: SAMPLE_ORIEN, stage: 'Regular', outfit: null }}
    {#key party}
      <div class="stage" class:party={party > 0}>
        <section class="pack">
          <div class="stickers">
            {#each MOODS as m (m)}
              <span class="sticker-cell"><Sticker seed={face.seed} mood={m} stage={face.stage} outfit={face.outfit} size={phoneLayout ? 64 : 68} label={mood(m)}/><small>{mood(m)}</small></span>
            {/each}
          </div>
          <p class="hint" class:have={packOwned && !gift && !!pet}>{stickerHint}</p>
        </section>
        {#if party}<div class="burst" aria-hidden="true">{#each Array(10) as _, i}<i style:--a="{i * 36}deg"><Ray size={14}/></i>{/each}</div>{/if}
      </div>
    {/key}
  {:else if onOrien}
    <!-- Outfits: your Orien wearing what's picked, or a sample one until you adopt. -->
    {#key party}
      <div class="stage" class:party={party > 0}>
        <section class="wearer">
          <div class="figure"><Orien seed={pet?.seed ?? SAMPLE_ORIEN} stage={pet?.stage ?? 'Regular'} outfit={outfitOf(look)} size={phoneLayout ? 150 : 176}/></div>
          {#if pet}
            <h2>{pet.name}</h2>
          {:else}
            <p class="hint">{t('Shown on a sample Orien. Adopt your own in Messages to dress it.')}</p>
          {/if}
        </section>
        {#if party}<div class="burst" aria-hidden="true">{#each Array(10) as _, i}<i style:--a="{i * 36}deg"><Ray size={14}/></i>{/each}</div>{/if}
      </div>
    {/key}
  {:else if onSkins}
    <!-- Skins: the lucky wheel you'd spin, and an envelope as it lands in a chat. -->
    {@const wheel = wheelOf(look)}
    {@const paper = envelopeOf(look)}
    {#key party}
      <div class="stage" class:party={party > 0}>
        <section class="skin" style:--glow={wheelSkin(wheel?.id).glow}>
          <div class="named"><span>{lookName(slotName.wheel)}</span><b>{wheel ? lookName(wheel.label) : plain.wheel}</b></div>
          <div class="figure"><Sample slot="wheel" item={wheel} name="" size={phoneLayout ? 136 : 150} turning/></div>
        </section>
        <section class="skin paper">
          <div class="named"><span>{lookName(slotName.envelope)}</span><b>{paper ? lookName(paper.label) : plain.envelope}</b></div>
          <div class="figure card"><Envelope gift={envelope} skin={paper?.id ?? null} picture={f.picture}/></div>
        </section>
        {#if party}<div class="burst" aria-hidden="true">{#each Array(10) as _, i}<i style:--a="{i * 36}deg"><Ray size={14}/></i>{/each}</div>{/if}
      </div>
    {/key}
  {:else if who}
    {@const bubble = bubbleOf(look)}
    {@const sign = emblemOf(look)}
    {@const effect = effectOf(look)}
    {#key party}
      <div class="stage" class:party={party > 0}>
        <section class="post">
          <div class="line">
            <Avatar name={who.name} file={who.picture} {look} load={f.picture} size={35}/>
            <span class="name signed"><span class="crop" use:named={look}>{who.name}</span><Sign {look} size={16}/></span>
            <time class="muted">{now}</time>
          </div>
          <p>{t('Seven days of mining without missing a checkpoint. ☀️')}</p>
        </section>
        <section class="chat">
          <Avatar name={who.name} file={who.picture} {look} load={f.picture} size={28}/>
          <div>
            <div class="byline"><span use:named={look}>{who.name}</span><Sign {look}/></div>
            <div class="bubble {bubble?.class ?? ''}" style={bubble?.style} bind:this={stageBubble}>{#if bubble?.rain}<Rain cell={10} under/>{/if}{t('gm everyone, look what I found in the shop')}</div>
            <!-- As under a message in a chat: what it was sent with, and again on a click. -->
            {#if played && lastSlot === 'send'}
              {@const again = played}
              <button class="sent" onclick={() => play(again)}><Sparkles size={11}/>{format('Sent with {0}', lookName(again.label))}</button>
            {/if}
          </div>
        </section>
        <section class="mini">
          {#if effect}<Effect item={effect}/>{/if}
          <div class="cover">{#if who.banner}<Picture file={who.banner} load={f.picture}/>{/if}</div>
          <div class="face look-seat"><Avatar name={who.name} file={who.picture} {look} load={f.picture} size={58}/></div>
          <h2><span use:named={look}>{who.name}</span>{#if sign}<Emblem item={sign} size={20}/>{/if}</h2>
          {#if sign}<small>{lookName(sign.label)}{sign.dates ? ' · ' + dates(sign) : ''}</small>{/if}
        </section>
        {#if party}<div class="burst" aria-hidden="true">{#each Array(10) as _, i}<i style:--a="{i * 36}deg"><Ray size={14}/></i>{/each}</div>{/if}
      </div>
    {/key}
  {/if}
{/snippet}

<!-- The changes, how to pay, and the button. -->
{#snippet checkout()}
  <div class="checkout">
    {#each changes as change (change.slot)}
      {@const item = change.id ? byId.get(change.id) : undefined}
      <div class="change">
        <span class="slot">{lookName(slotName[change.slot])}</span>
        <span class="grow crop">{item ? lookName(item.label) : plain[change.slot]}</span>
        <span class="muted">{!item ? t('Take off') : owns(item.id) ? (gift ? t('They have this') : t('Owned')) : shop?.free ? t('Free')
          : format(payWith === 'orn' ? '{0} ORN' : '{0} Rays', priceOf(item.id))}</span>
      </div>
    {/each}
    {#each basket as id (id)}
      <div class="change">
        <span class="slot">{lookName(slotName[byId.get(id)?.slot ?? 'send'])}</span>
        <span class="grow crop">{itemName(id)}</span>
        <span class="muted">{shop?.free ? t('Free') : format(payWith === 'orn' ? '{0} ORN' : '{0} Rays', priceOf(id))}</span>
      </div>
    {/each}
    {#if !picked && !onStickers}
      <p class="hint">{join(gift ? format('Pick something for {0}. It’s theirs to wear when they like.', gift.name)
        : t('Pick items to try them on together. Nothing is bought until you say so.'), !!shop && !shop.free && t('Pay with Rays or ORN.'))}</p>
    {/if}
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
    {/if}
    {#if orphan}
      <p class="hint" role="alert">{t('Adopt an Orien to use stickers: they’re of your own Orien.')}</p>
    {:else if choosing && payWith === 'orn'}
      {#if ornOff}<p class="hint" role="alert">{tr(ornOff)}</p>{/if}
    {:else if blocked}
      <p class="hint" role="alert">{f.rays?.reason ? format('To shop: {0}.', tr(f.rays.reason)) : t('Your account can’t shop right now.')}</p>
    {:else if short && buying.length}
      <p class="hint" role="alert">{join(format('You need {0} more ready Rays.', short),
        !ornOff && t('Or pay with ORN.'))}</p>
    {/if}
    {#if canAct}
      <button class="action primary" disabled={locked} onclick={confirm}>{label}</button>
    {/if}
    {#if choosing && payWith === 'orn'}
      {#if !ornOff}<small>{t('Plus the network fee. Rays you earn are the better deal.')}</small>{/if}
    {:else if !gift && buying.length && !shop?.free && !short && !orphan}
      <small>{format('{0} Rays left after. Items are yours for good.', numbers.format((shop?.balance ?? 0) - cost))}</small>
    {/if}
  </div>
{/snippet}

<!-- Owned by slot, or the shop by group. -->
{#snippet shelf()}
  {#if view === OWNED}
    {#if shop?.free && wardrobe.length}
      <p class="note">{t('Everything in the shop is yours, so this shows what you’re wearing. Pick from any tab to wear something else.')}</p>
    {/if}
    {#each wardrobe as { slot, items: held } (slot)}
      {@const worn = base?.[slot] ?? null}
      <!-- Send effects are kept, not worn: no plain choice, and each is simply yours. -->
      {@const keep = kept(slot)}
      <h3 class="head" data-sticky-header={phoneLayout ? '' : undefined}>
        <span>{lookName(keep && slot === 'send' ? SENDING : slotName[slot])}</span>
        {#if !shop?.free}<small>{format('{0} owned', held.length)}</small>{/if}
      </h3>
      <div class="grid">
        {#if !keep}
          <button class="cell" aria-pressed={!look[slot]} onclick={() => bare(slot)}>
            <span class="sample">{#if who}<Sample {slot} name={who.name} picture={who.picture} load={f.picture} size={48} orien={sample(slot)}/>{/if}</span>
            <span class="label">{plain[slot]}</span>
            <span class="state ui-chip" class:have={!worn}>{worn ? t('Take off') : t('Wearing')}</span>
          </button>
        {/if}
        {#each held as item (item.id)}
          {@const gifted = sold.get(item.id)?.gift_from}
          <button class="cell" data-id={item.id} aria-pressed={pressed(item)} onclick={() => pick(item)}>
            <span class="sample">{#if who}<Sample {item} name={who.name} picture={who.picture} load={f.picture} size={48} orien={sample(item.slot)}/>{/if}</span>
            <span class="label">{lookName(item.label)}</span>
            <span class="state ui-chip" class:have={worn === item.id || !!gifted || keep}>{worn === item.id ? t('Wearing')
              : gifted ? format('Gift from {0}', gifted) : keep ? t('Yours') : lookName(item.group)}</span>
          </button>
        {/each}
      </div>
    {:else}
      <div class="empty" role="status">
        <p>{shop?.free ? t('Everything in the shop is yours. You’re not wearing anything from it yet.')
          : shop ? t('Nothing here yet. What you buy, or are given, shows up here to wear any time.') : t('Loading…')}</p>
        {#if shop}<button class="action tiny" onclick={() => tab = 'All'}>{t('Browse the shop')}</button>{/if}
      </div>
    {/each}
  {/if}
  {#if view === SENDING}
    <p class="note">{t('Bought once, yours to keep. Pick one when you send a message and it plays for everyone in the chat.')}</p>
  {/if}
  {#each view === OWNED ? [] : groups as group (group.slot + group.group)}
    <h3 class="head" data-sticky-header={phoneLayout ? '' : undefined}>
      <!-- Send effects name themselves: their group says it all. -->
      <span>{!group.group ? lookName(slotName[group.slot])
        : (!kept(group.slot) && (view === 'All' || (tabs.find(t => t.label === view)?.slots.length ?? 0) > 1) ? lookName(slotName[group.slot]) + ' · ' : '') + lookName(group.group)}</span>
      <small>{shop?.free ? t('Free') : priced(group)}</small>
    </h3>
    <!-- A sticker pack takes a whole row, its stickers side by side. -->
    {@const whole = group.slot === 'stickers'}
    <div class="grid" class:whole>
      {#each group.items as item (item.id)}
        <button class="cell" data-id={item.id} aria-pressed={pressed(item)} onclick={() => pick(item)}>
          <span class="sample">
            {#if who}<Sample {item} name={who.name} picture={who.picture} load={f.picture} size={whole ? 52 : 48} orien={sample(item.slot)} all={whole}/>{/if}
          </span>
          <span class="label">{lookName(item.label)}</span>
          {#if item.dates}<span class="state">{dates(item)}</span>{:else if !group.group}<span class="state">{lookName(item.group)}</span>{/if}
          <span class="state ui-chip" class:have={owns(item.id) || (!gift && shop?.free)}>{status(item)}</span>
        </button>
      {/each}
    </div>
  {/each}
{/snippet}

<!-- The balances, the gift choice and any notice: one set for both layouts. -->
{#snippet notices()}
  {#if notFound}<div class="notice" role="alert">{notFound}</div>{/if}
  {#if f.shopIssue && !shop}
    <div class="notice" role="alert">{tr(f.shopIssue)}<button class="action" onclick={() => f.loadShop()}>{t('Try again')}</button></div>
  {/if}
{/snippet}

{#snippet tabRow(choose: (label: string) => void, cls: string)}
  <!-- All and Owned span every slot; a hairline sets them apart from the sections. -->
  <div class={cls} role="tablist" data-sticky-header>
    <button class="ui-chip" role="tab" aria-selected={view === 'All'} onclick={() => choose('All')}>{lookName('All')}</button>
    {#if !gift}
      <button class="ui-chip" role="tab" aria-selected={view === OWNED} onclick={() => choose(OWNED)}>
        {t('Owned')}{#if shop && !shop.free}<small>{numbers.format(mine.length)}</small>{/if}
      </button>
    {/if}
    <span class="split" aria-hidden="true"></span>
    {#each sections.map(s => s.label) as label}
      <button class="ui-chip" role="tab" aria-selected={view === label} use:seen={view === label} onclick={() => choose(label)}>{lookName(label)}</button>
    {/each}
  </div>
{/snippet}

{#if phoneLayout}
  <div class="shop pshop" bind:this={root}>
    {#if onStickers}
      <!-- Pinned: a few of the pack's stickers, and whose they are. -->
      {@const face = stickerFace ?? { seed: SAMPLE_ORIEN, stage: 'Regular', outfit: null }}
      <div class="strip">
        <div class="peek">{#each MOODS.slice(0, 3) as m (m)}<Sticker seed={face.seed} mood={m} stage={face.stage} outfit={face.outfit} size={50} label={mood(m)}/>{/each}</div>
        <div class="who">
          {#if packItem}<div class="nm"><span class="crop">{lookName(packItem.label)}</span></div>{/if}
          <small class="hint">{stickerHint}</small>
        </div>
        <div class="acts">
          <button class="icon" aria-label={t('Preview')} title={t('Preview')} onclick={() => sheet = true}><Maximize size={18}/></button>
          {#if picked}<button class="link" onclick={() => { reset(); haptic('select'); }}>{t('Reset')}</button>{/if}
        </div>
      </div>
    {:else if onOrien}
      <!-- Pinned: your Orien (or a sample one) in what's picked. -->
      <div class="strip">
        <div class="seat"><Orien seed={pet?.seed ?? SAMPLE_ORIEN} stage={pet?.stage ?? 'Regular'} outfit={outfitOf(look)} size={62}/></div>
        <div class="who">
          {#if pet}<div class="nm"><span class="crop">{pet.name}</span></div>{/if}
          <small class="hint">{pet ? t('Outfits are worn by your Orien.') : t('Shown on a sample Orien. Adopt your own in Messages to dress it.')}</small>
        </div>
        <div class="acts">
          <button class="icon" aria-label={t('Preview')} title={t('Preview')} onclick={() => sheet = true}><Maximize size={18}/></button>
          {#if picked}<button class="link" onclick={() => { reset(); haptic('select'); }}>{t('Reset')}</button>{/if}
        </div>
      </div>
    {:else if onSkins}
      {@const wheel = wheelOf(look)}
      {@const paper = envelopeOf(look)}
      <!-- Pinned: the wheel and the envelope in the skins picked, each named under it. -->
      <div class="strip">
        <div class="skins">
          <span class="worn"><span class="pic"><Sample slot="wheel" item={wheel} name="" size={44}/></span><small>{wheel ? lookName(wheel.label) : plain.wheel}</small></span>
          <span class="worn"><span class="pic"><Sample slot="envelope" item={paper} name="" size={44}/></span><small>{paper ? lookName(paper.label) : plain.envelope}</small></span>
        </div>
        <div class="acts">
          <button class="icon" aria-label={t('Preview')} title={t('Preview')} onclick={() => sheet = true}><Maximize size={18}/></button>
          {#if changes.length}<button class="link" onclick={() => { trying = {}; haptic('select'); }}>{t('Reset')}</button>{/if}
        </div>
      </div>
    {:else if who}
      {@const bubble = bubbleOf(look)}
      <!-- Pinned: you, wearing what's picked. Tap anything below and it changes at once. -->
      <div class="strip">
        <div class="seat"><Avatar name={who.name} file={who.picture} {look} load={f.picture} size={48}/></div>
        <div class="who">
          <div class="nm"><span class="crop" use:named={look}>{who.name}</span><Sign {look} size={15}/></div>
          <div class="bubble {bubble?.class ?? ''}" style={bubble?.style} bind:this={stripBubble}>{#if bubble?.rain}<Rain cell={10} under/>{/if}{t('gm everyone, look what I found in the shop')}</div>
        </div>
        <div class="acts">
          <button class="icon" aria-label={t('Preview')} title={t('Preview')} onclick={() => sheet = true}><Maximize size={18}/></button>
          {#if picked}<button class="link" onclick={() => { reset(); haptic('select'); }}>{t('Reset')}</button>{/if}
        </div>
      </div>
    {/if}
    <div class="bal">
      <div class="balance">
        <Ray size={22}/>
        {#if shop}
          <div>
            <strong>{shop.free ? t('Everything is yours') : format('{0} Rays', numbers.format(shop.balance))}</strong>
            <small>{shop.free ? t('Wear anything, and gift it for free.')
              : t('ready to spend')}</small>
          </div>
        {:else}
          <div><strong>{t('Rays shop')}</strong><small>{f.shopIssue ? tr(f.shopIssue) : t('Loading…')}</small></div>
        {/if}
      </div>
      {#if shop && !shop.free && wallet}
        <div class="balance orn">
          <Mark size={18}/>
          <div>
            <strong>{settings.hidden || !wallet.balance ? 'ORN' : ornText(wallet.balance) + ' ORN'}</strong>
            <small>{t('1 ORN per Ray')}</small>
          </div>
        </div>
      {/if}
      <div class="grow"></div>
      {#if !gift}
        <button class="icon gifting" aria-label={t('Gift to someone')} title={t('Gift to someone')} aria-pressed={asking} onclick={() => { asking = !asking; notFound = ''; }}><Gift size={20}/></button>
      {/if}
    </div>
    {#if gift}
      <div class="forrow">
        <Gift size={15}/><span>{t('For')}</span>
        <Avatar name={gift.name} file={gift.picture} look={gift.look} load={f.picture} size={26}/>
        <strong class="crop" use:named={gift.look}>{gift.name}</strong>
        <div class="grow"></div>
        <button class="icon" aria-label={t('Stop gifting')} onclick={stopGift}><X size={16}/></button>
      </div>
    {:else if asking}
      <form class="askrow" onsubmit={e => { e.preventDefault(); submit(); }}>
        <!-- svelte-ignore a11y_autofocus (Opened on purpose to type a name.) -->
        <input class="field" bind:value={name} placeholder={t('Their name')} aria-label={t('Who the gift is for')} autofocus maxlength="30" autocapitalize="none" autocorrect="off" enterkeyhint="go" autocomplete="off" spellcheck="false" onkeydown={keys}/>
        <button class="action tiny" disabled={!name.trim() || finding}>{finding ? t('Loading…') : t('Next')}</button>
        {@render suggestions()}
      </form>
    {/if}
    {@render notices()}
    {@render tabRow(go, 'ptabs')}
    <div class="scroll" bind:this={scroller}>
      {@render shelf()}
    </div>
    {#if picked}
      <div class="bar">
        <button class="sum" onclick={() => sheet = true} aria-label={t('Trying on')}>
          <span class="top"><b class="crop">{summary}</b><ChevronDown size={14} style="transform:rotate(180deg)"/></span>
          <small class="crop" class:bad={paidBad}>{paidFrom}</small>
        </button>
        {#if canAct}
          <button class="action primary" disabled={locked} onclick={confirm}>{label}</button>
        {/if}
      </div>
    {/if}
    {#if sheet && who}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (The Done button closes it too.) -->
      <div class="veil" onclick={() => sheet = false}></div>
      <div class="sheet" role="dialog" aria-modal="true" aria-label={heading}>
        <div class="grab" aria-hidden="true"></div>
        <div class="title">
          <h3>{heading}</h3>
          <div class="grow"></div>
          {#if picked}<button class="link" onclick={reset}>{t('Reset')}</button>{/if}
          {#if !gift && !onStickers && Object.values(base ?? {}).some(Boolean)}
            <button class="link" onclick={() => trying = Object.fromEntries(kinds.filter(slot => !kept(slot)).map(slot => [slot, null]))}>{t('Take all off')}</button>
          {/if}
          <button class="link done" onclick={() => sheet = false}>{t('Done')}</button>
        </div>
        <div class="sbody">
          {@render stage()}
          {@render checkout()}
        </div>
      </div>
    {/if}
  </div>
{:else}
<div class="shop" class:narrow>
  <main>
    <div class="band">
      <div class="balance">
        <Ray size={28}/>
        {#if shop}
          <div>
            <strong>{shop.free ? t('Everything is yours') : format('{0} Rays', numbers.format(shop.balance))}</strong>
            <small>{shop.free ? t('Wear anything, and gift it for free.')
              : t('ready to spend')}</small>
          </div>
        {:else}
          <div><strong>{t('Rays shop')}</strong><small>{f.shopIssue ? tr(f.shopIssue) : t('Loading…')}</small></div>
        {/if}
      </div>
      {#if shop && !shop.free && wallet}
        <!-- The same items for ORN, one per Ray, from the wallet open now. -->
        <div class="balance orn">
          <Mark size={22}/>
          <div>
            <strong>{settings.hidden || !wallet.balance ? 'ORN' : ornText(wallet.balance) + ' ORN'}</strong>
            <small>{wallet.name ? format('in {0} · 1 ORN per Ray', wallet.name) : t('in this wallet · 1 ORN per Ray')}</small>
          </div>
        </div>
      {/if}
      <div class="grow"></div>
      {#if gift}
        <div class="for">
          <Gift size={15}/><span>{t('For')}</span>
          <Avatar name={gift.name} file={gift.picture} look={gift.look} load={f.picture} size={24}/>
          <strong use:named={gift.look}>{gift.name}</strong>
          <button class="icon" aria-label={t('Stop gifting')} title={t('Stop gifting')} onclick={stopGift}><X size={14}/></button>
        </div>
      {:else if asking}
        <form class="ask" onsubmit={e => { e.preventDefault(); submit(); }}>
          <!-- svelte-ignore a11y_autofocus (Opened on purpose to type a name.) -->
          <input class="field" bind:value={name} placeholder={t('Their name')} aria-label={t('Who the gift is for')} autofocus maxlength="30" autocomplete="off" spellcheck="false" onkeydown={keys}/>
          <button class="action tiny" disabled={!name.trim() || finding}>{finding ? t('Loading…') : t('Next')}</button>
        {@render suggestions()}
          <button type="button" class="icon" aria-label={t('Cancel')} onclick={() => { asking = false; notFound = ''; }}><X size={14}/></button>
        </form>
      {:else}
        <button class="action tiny gifting" onclick={() => asking = true}><Gift size={14}/>{t('Gift to someone')}</button>
      {/if}
    </div>
    {@render notices()}
    {@render tabRow(label => tab = label, 'tabs')}
    {@render shelf()}
  </main>

  <aside bind:this={side}>
    {#if who}
      <div class="title">
        <h3>{heading}</h3>
        <div class="grow"></div>
        {#if picked}<button class="link" onclick={reset}>{t('Reset')}</button>{/if}
        {#if !gift && !onStickers && Object.values(base ?? {}).some(Boolean)}
          <button class="link" onclick={() => trying = Object.fromEntries(kinds.filter(slot => !kept(slot)).map(slot => [slot, null]))}>{t('Take all off')}</button>
        {/if}
      </div>
      {@render stage()}
      {@render checkout()}
    {/if}
  </aside>
</div>
{/if}

{#if paying}
  {@const plan = paying}
  <ShopPay items={plan.items} gift={plan.gift} close={() => { if (paying === plan) paying = undefined; }} done={order => paidInOrn(order, plan)}/>
{/if}

<style>
  /* The phone's 1.x page has no Community styles around the shop, so the shop says this itself. */
  .grow { flex: 1; min-width: 0; }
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
  .ask, .askrow { position: relative; }
  .matches { position: absolute; top: calc(100% + 4px); left: 0; z-index: 5; width: min(280px, 100%); min-width: 220px; display: grid; padding: 4px 0;
    background: var(--rail); border: 1px solid var(--stroke); border-radius: 9px; box-shadow: 0 6px 20px #0003; }
  .match { display: flex; align-items: center; gap: 9px; min-width: 0; padding: 6px 12px; text-align: left; font-size: 13px; color: var(--ink); }
  .match.active { background: var(--selected); color: var(--accent); }
  .gifting { gap: 6px; }
  .tabs, .ptabs { display: flex; gap: 6px; padding-block: 8px; border-bottom: 1px solid var(--stroke); z-index: 2;
    overflow-x: auto; scrollbar-width: none; }
  .tabs::-webkit-scrollbar, .ptabs::-webkit-scrollbar { display: none; }
  /* Room after the last tab when the row scrolls sideways on a phone. */
  .tabs::after, .ptabs::after { content: ''; flex: none; width: 1px; }
  .tabs button, .ptabs button { flex: none; }
  .tabs small, .ptabs small { font-size: 11.5px; color: var(--quiet); font-variant-numeric: tabular-nums; }
  .split { flex: none; width: 1px; margin-block: 12px; background: var(--divider); }
  .note, .empty { margin: 0; padding-block: 16px; font-size: 12.5px; color: var(--dim); line-height: 1.45; }
  .note { margin-inline: calc(var(--gutter) * -1); padding-inline: var(--gutter); border-bottom: 1px solid var(--divider); }
  .empty { display: flex; flex-direction: column; align-items: flex-start; gap: 12px; padding-block: 28px; }
  .empty p { margin: 0; max-width: 420px; }
  .head { display: flex; align-items: baseline; justify-content: space-between; padding-block: 20px 9px; font-size: 12px; font-weight: 560;
    color: var(--quiet); border-bottom: 1px solid var(--divider); text-transform: none; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(148px, 1fr)); padding-inline: 0; overflow: hidden; }
  .grid.whole { grid-template-columns: minmax(0, 1fr); }
  .whole .sample { height: 76px; overflow: hidden; }
  /* A sticker pack: its eight stickers four by two, ruled edge to edge like the shop's grid. */
  .pack { display: flex; flex-direction: column; gap: 14px; padding-block: 0 16px !important; }
  .stickers { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 1px; margin-inline: calc(var(--gutter) * -1);
    background: var(--divider); border-bottom: 1px solid var(--divider); }
  .sticker-cell { display: flex; flex-direction: column; align-items: center; gap: 1px; min-width: 0; padding: 10px 2px 8px; background: var(--panel); }
  .sticker-cell small { font-size: 11px; color: var(--dim); max-width: 100%; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .pack .hint.have { color: var(--accent); }
  .peek { flex: none; display: flex; align-items: center; padding: 2px 0; }
  .peek :global(.sticker + .sticker) { margin-left: -16px; }
  /* Shared hairlines like a table: each cell draws its right and bottom rule. */
  .cell { position: relative; display: flex; flex-direction: column; align-items: flex-start; gap: 3px; min-width: 0; text-align: left;
    padding: 14px 12px 13px var(--gutter); border-right: 1px solid var(--divider); border-bottom: 1px solid var(--divider); margin: 0 -1px -1px 0; }
  .cell:hover { background: color-mix(in oklab, var(--surface) 55%, transparent); }
  .cell[aria-pressed=true] { background: color-mix(in oklab, var(--accent) 7%, transparent); box-shadow: inset 0 -2px 0 var(--accent); }
  .sample { height: 64px; width: 100%; display: flex; align-items: center; margin-bottom: 4px; min-width: 0; }
  .label { font-size: 13px; font-weight: 550; color: var(--ink); }
  .state { font-size: 11.5px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .state.ui-chip { min-height: 21px; padding: 2px 7px; }
  .state.have { color: var(--accent); background: color-mix(in srgb, var(--accent) 12%, transparent); }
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
  .mini { position: relative; isolation: isolate; padding-top: 0 !important; }
  /* What the message was sent with, quiet under it as in a chat. */
  .sent { display: flex; align-items: center; gap: 4px; margin: 5px 0 0 3px; font-size: 11px; color: var(--dim); }
  .sent:hover { color: var(--ink); }
  /* Outfits: the Orien stands in the middle of the preview, its name under it. */
  .wearer { display: flex; flex-direction: column; align-items: center; gap: 6px; padding-block: 20px 18px !important; text-align: center;
    background: radial-gradient(ellipse 70% 60% at 50% 45%, color-mix(in oklab, var(--accent) 9%, transparent), transparent); }
  .wearer .figure { line-height: 0; }
  .wearer h2 { margin: 0; font-size: 17px; font-weight: 600; letter-spacing: -.02em; }
  .wearer .hint { max-width: 260px; }
  /* Skins: each one named on a hairline row, then drawn in the middle with its own light behind. */
  .skin { display: flex; flex-direction: column; gap: 14px; padding-block: 0 20px !important; }
  .skin .named { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; margin-inline: calc(var(--gutter) * -1);
    padding: 11px var(--gutter) 10px; border-bottom: 1px solid var(--divider); font-size: 12px; color: var(--dim); }
  .skin .named b { color: var(--ink); font-size: 13px; font-weight: 560; text-align: right; }
  .skin .figure { display: flex; justify-content: center; padding-block: 6px; line-height: 0;
    background: radial-gradient(closest-side, color-mix(in srgb, var(--glow, var(--accent)) 26%, transparent), transparent); }
  .skin .card { padding-block: 0; background: none; line-height: 1.25; }
  .skin .card > :global(*) { width: 240px; max-width: 100%; }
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

  /* ---- iPhone ----
     Pinned preview on top, the catalogue scrolling under it, a buy bar below,
     and the full preview and checkout in a sheet. Hairlines run edge to edge;
     nothing is boxed. */
  .pshop { position: relative; display: flex; flex-direction: column; overflow: hidden; --gutter: 16px; --pad: 16px; background: var(--background); }
  .pshop .strip, .pshop .bal, .pshop .forrow, .pshop .askrow, .pshop .notice, .pshop .ptabs, .pshop .bar { padding-inline: var(--gutter); }
  .strip { flex: none; display: flex; align-items: center; gap: 12px; padding-block: 10px; background: var(--panel); border-bottom: 1px solid var(--divider); }
  .seat { flex: none; line-height: 0; padding: 4px; }
  /* Skins: the wheel and the envelope share the strip, a hairline between them. */
  .skins { flex: 1; min-width: 0; display: flex; align-items: stretch; align-self: stretch; margin-block: -10px; margin-left: calc(var(--gutter) * -1); }
  .worn { flex: 1 1 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 5px; min-width: 0; padding: 10px 8px 9px; }
  .worn + .worn { border-left: 1px solid var(--divider); }
  .worn:last-child { border-right: 1px solid var(--divider); }
  .pic { height: 50px; display: flex; align-items: center; }
  .worn small { font-size: 12px; font-weight: 560; color: var(--ink); text-align: center; line-height: 1.2; }
  .strip .hint { font-size: 12px; line-height: 1.35; }
  .who { flex: 1; min-width: 0; display: flex; flex-direction: column; align-items: flex-start; gap: 5px; }
  .nm { display: flex; align-items: center; min-width: 0; max-width: 100%; font-size: 15px; font-weight: 600; }
  .strip .bubble { max-width: 100%; padding: 7px 12px; font-size: 13px; line-height: 1.3; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .strip .bubble:not(:global(.look-bubble)) { background: var(--selected); }
  .acts { flex: none; display: flex; flex-direction: column; align-items: flex-end; gap: 0; }
  .acts .link { min-height: 32px; padding-inline: 4px; font-size: 13px; }
  .bal { flex: none; display: flex; align-items: center; gap: 0; padding-block: 8px; border-bottom: 1px solid var(--divider); }
  .bal .balance { gap: 9px; }
  .bal .balance strong { font-size: 16px; }
  .bal .balance > div { min-width: 0; }
  .bal .balance small { font-size: 11.5px; line-height: 1.25; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .bal .balance:not(.orn) { flex: 1 1 auto; min-width: 0; }
  .bal .balance.orn { flex: none; margin: 0 0 0 12px; padding: 2px 0 2px 12px; align-self: center; }
  .bal .balance.orn strong { font-size: 14.5px; white-space: nowrap; }
  .bal .grow { flex: none; width: 4px; }
  .gifting { color: var(--ink); min-width: 44px; min-height: 44px; margin-right: -10px; }
  .gifting[aria-pressed=true] { color: var(--accent); }
  .forrow, .askrow { flex: none; display: flex; align-items: center; gap: 8px; min-height: 52px; font-size: 14px; border-bottom: 1px solid var(--divider); }
  .forrow > span { color: var(--dim); }
  .forrow strong { font-weight: 600; max-width: 40%; }
  .forrow .icon { margin-right: -12px; }
  .askrow .field { flex: 1; min-width: 0; min-height: 40px; padding: 0 12px; }
  .askrow .action { min-height: 40px; }
  .askrow .matches { top: 100%; left: 0; right: 0; width: auto; border-radius: 0; border-inline: 0; box-shadow: 0 10px 20px #0004; }
  .askrow .match { min-height: 48px; padding-inline: var(--gutter); font-size: 14px; }
  .pshop .notice { flex: none; display: flex; flex-direction: column; align-items: flex-start; gap: 10px; padding-block: 12px; font-size: 13px; color: var(--dim); border-bottom: 1px solid var(--divider); }
  .ptabs { flex: none; gap: 20px; border-bottom: 1px solid var(--stroke); overflow-x: auto; scrollbar-width: none; background: var(--background); }
  .ptabs button { min-height: 44px; padding: 0 2px; font-size: 14px; }
  /* Wallet 1.x also styles any phone .scroll (side margins, its own padding, a rounded mask),
     so the shop's holder says so again with more weight. */
  .pshop .scroll { margin: 0; border-radius: 0; -webkit-mask: none; mask: none; padding: 0 var(--gutter) 24px; }
  .scroll { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; padding: 0 var(--gutter) 24px; -webkit-overflow-scrolling: touch; }
  /* A section's name stays under the tabs while its items scroll. */
  .scroll .head { padding-block: 14px 8px; }
  .pshop .grid { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .pshop .grid.whole { grid-template-columns: minmax(0, 1fr); }
  .pshop .whole .cell .sample { height: 70px; }
  .pshop .cell { min-height: 124px; padding: 12px 8px 11px var(--gutter); }
  .pshop .cell .sample { height: 58px; }
  .pshop .cell .label { line-height: 1.25; }
  .pshop .cell:active { background: color-mix(in oklab, var(--accent) 10%, transparent); }
  .pshop .cell[aria-pressed=true] .label::after { content: ''; display: inline-block; width: 6px; height: 6px; margin-left: 6px; border-radius: 50%; background: var(--accent); vertical-align: 1px; }
  .bar { flex: none; display: flex; align-items: center; gap: 12px; padding-block: 10px calc(10px + var(--shop-safe, 0px)); border-top: 1px solid var(--stroke); background: var(--panel); }
  .sum { flex: 0 1 30%; min-width: 0; display: flex; flex-direction: column; align-items: flex-start; gap: 1px; min-height: 44px; justify-content: center; text-align: left; }
  .sum .top { display: flex; align-items: center; gap: 4px; max-width: 100%; font-size: 14px; }
  .sum b { font-weight: 600; }
  .sum small { max-width: 100%; font-size: 11.5px; color: var(--dim); }
  .sum small.bad { color: var(--bad); }
  .bar .primary { flex: 1; min-width: 0; min-height: 48px; padding-inline: 8px; font-size: 14.5px; line-height: 1.15; background: var(--accent); color: var(--background); border-color: transparent; }
  .veil { position: absolute; inset: 0; z-index: 20; background: #0007; animation: fade .2s ease-out; }
  .sheet { position: absolute; left: 0; right: 0; bottom: 0; z-index: 21; max-height: 90%; display: flex; flex-direction: column; background: var(--panel);
    border-radius: 16px 16px 0 0; border-top: 1px solid var(--stroke); box-shadow: 0 -12px 40px #0006; animation: rise .26s cubic-bezier(.2,.8,.2,1); }
  .grab { flex: none; width: 36px; height: 5px; margin: 8px auto 0; border-radius: 3px; background: var(--divider); }
  .sheet .title { flex: none; padding-block: 8px 4px; border-bottom: 1px solid var(--divider); gap: 4px; margin-inline: 0; padding-inline: var(--gutter); }
  .sheet .title h3 { font-size: 17px; font-weight: 600; letter-spacing: -.02em; }
  .sheet .title .link { min-height: 44px; padding-inline: 8px; font-size: 14px; }
  .sheet .title .link.done { font-weight: 600; color: var(--accent); margin-right: -8px; }
  .sbody { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; padding-bottom: calc(16px + var(--shop-safe, 0px)); }
  .sbody .checkout { padding-inline: var(--gutter); margin-inline: 0; }
  .sbody .primary { min-height: 48px; background: var(--accent); color: var(--background); border-color: transparent; }
  .sbody .pay { margin-inline: calc(var(--gutter) * -1); }
  .sbody .stage section, .sbody .stage { margin-inline: 0; }
  .sbody .stage section { padding-inline: var(--gutter); }
  .sbody .cover { margin-inline: calc(var(--gutter) * -1); }
  @keyframes rise { from { transform: translateY(100%); } }
  @keyframes fade { from { opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .sheet, .veil { animation: none; } }
</style>
