<script lang="ts">
  // Your Orien, the AI pet that lives under the group chat in Messages: the
  // egg and adopting, hatching and naming, then the chat itself, with what
  // it remembers about you and its pantry beside it on wide windows. Dress
  // swaps the chat for its wardrobe (Wardrobe.svelte).
  import { onMount, tick } from 'svelte';
  import Back from '@lucide/svelte/icons/chevron-left';
  import Info from '@lucide/svelte/icons/panel-right';
  import Up from '@lucide/svelte/icons/arrow-up';
  import Shirt from '@lucide/svelte/icons/shirt';
  import { display } from '../../preferences.svelte.ts';
  import type { Label } from '../../labels.ts';
  import { submitOnEnter, type Act } from '../../services/messages.ts';
  import { zone, type Pet, type PetMessage, type PetState } from '../../services/pets.ts';
  import { problem } from '../messages/model.ts';
  import Orien from './Orien.svelte';
  import PetAvatar from './PetAvatar.svelte';
  import { bubbleOf } from '../looks/looks.ts';
  import Rain from '../looks/Rain.svelte';
  import Avatar from '../messages/Avatar.svelte';
  import { level } from './orien.ts';
  import PetPay from './PetPay.svelte';
  import Wardrobe from './Wardrobe.svelte';
  import { feed as feedState } from '../community/feed.svelte.ts';
  import { byId } from '../looks/looks.ts';
  import { OUTFIT_SLOTS, type Outfit } from './outfits.ts';
  import { ago } from '../exchange/clock.ts';
  import { remembered } from './memory.ts';

  let { act, narrow, back, changed, closed = false }: {
    act: Act; narrow: boolean; back: () => void; changed: (readThrough?: number) => void; closed?: boolean;
  } = $props();
  const shown = display();
  const { t, tr, format, settings, lookName } = shown;
  const lang = () => settings.language;
  const list = $derived(new Intl.ListFormat(settings.language, { type: 'unit' }));
  // Outfits are bought through the Rays shop, which Messages reaches when Community is in this build.
  const shop = (() => { try { return feedState(); } catch { return undefined; } })();
  const myBubble = $derived(bubbleOf(shop?.shop?.worn ?? shop?.you?.look));

  let view = $state.raw<PetState>();
  let shut = $state(false);
  let messages = $state.raw<PetMessage[]>([]);
  let more = $state(false);
  let issue = $state('');
  let draft = $state('');
  let typing = $state(false);
  let busy = $state(false);
  let naming = $state('');
  let hatching = $state<string>();
  let eating = $state(false);
  let paying = $state<{ item: 'adopt' | 'food'; meals: number }>();
  let forgetting = $state(false);
  /** Their own edit of what it remembers, while they write it. */
  let rewriting = $state<string>();
  let showing = $state(false);
  let dressing = $state(false);
  let width = $state(900);
  let log = $state<HTMLDivElement>();
  let input = $state<HTMLTextAreaElement>();
  let disposed = false;

  const pet = $derived(view?.pet ?? null);
  const wide = $derived(width >= 760);
  const said = (key: string) => t(key as Label);
  const levelName = (stage: string) => said(level(stage));
  const day = $derived(new Intl.DateTimeFormat(settings.language, { weekday: 'long', month: 'short', day: 'numeric' }));
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));
  const count = $derived(Array.from(draft.trim()).length);
  const ready = $derived(!!pet?.chat && !typing && count > 0 && count <= 500 && !busy);

  function fail(error: unknown) {
    if (disposed) return;
    issue = typeof error === 'string' && /\s/.test(error) ? error : problem(error);
  }

  async function load(open = !document.hidden) {
    try {
      const next = await act({ kind: 'pet', tz: zone(), open, lang: lang() });
      if (disposed) return;
      const before = view;
      view = next;
      shut = false;
      // An egg paid for while this was open hatches in front of you.
      if (next.pet && before && (!before.pet || (!next.pet.name && next.pet.seed !== before.pet.seed))) void hatch();
      // Another of their Oriens came to Messages: its own chat, from the start.
      if (before?.pet && next.pet && next.pet.seed !== before.pet.seed) { messages = []; more = false; rewriting = undefined; }
      if (next.pet?.name && (next.pet.last?.id ?? 0) > (messages.at(-1)?.id ?? 0)) await history();
      if (open && !disposed) changed(next.pet?.last?.id);
    } catch (error) {
      if (error === 'not-found' || error === 'pet-closed') shut = true;
      else fail(error);
    }
  }

  async function history(before?: number) {
    const page = await act({ kind: 'pethistory', before });
    if (disposed) return;
    messages = before ? [...page.messages.filter((m: PetMessage) => m.id < before), ...messages] : page.messages;
    more = page.more;
    if (!before) void tick().then(bottom);
  }

  function bottom() { log?.scrollTo({ top: log.scrollHeight }); }

  /** New clothes: on here at once, and in the Messages list. */
  function dressed(outfit: Outfit | null) {
    if (view?.pet) view = { ...view, pet: { ...view.pet, outfit } };
    changed();
  }
  const outfit = $derived(pet?.outfit ?? null);
  const worn = $derived(OUTFIT_SLOTS.map(slot => outfit?.[slot]).filter((id): id is string => !!id && byId.has(id)));

  async function hatch() {
    for (const [stage, ms] of [['w1', 900], ['w2', 900], ['w3', 700], ['pop', 340]] as const) {
      hatching = stage;
      await new Promise(next => setTimeout(next, ms));
      if (disposed) return;
    }
    hatching = 'born';
    await new Promise(next => setTimeout(next, 600));
    hatching = undefined;
  }

  function adopted(next: PetState, rays = false) {
    paying = undefined;
    const fresh = !!next.pet && (!view?.pet || (!next.pet.name && next.pet.seed !== view.pet.seed));
    if (fresh && view?.pet) { messages = []; more = false; }
    view = next;
    if (fresh) void hatch();
    // Rays spent here: the Rays count in Community shows it at once.
    if (rays) void shop?.updateRays();
    changed();
  }
  // An Orien takes Rays only. A Market from before names no Rays prices:
  // then the usual ones show, and nothing can be paid (the free accounts aside).
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));
  const price = (rays: number) => rays === 1 ? t('1 Ray') : format('{0} Rays', numbers.format(rays));
  const perDay = (rays: number) => rays === 1 ? t('1 Ray a day') : format('{0} Rays a day', numbers.format(rays));
  const rays = $derived(view?.prices.rays);
  const payable = $derived(!!view && (view.free || !!rays));

  // The Market marks the chat read on an open /pets/me request. Replies to
  // naming, feeding and chatting arrive directly, outside that read path.
  async function displayed(replies: PetMessage[]) {
    await tick();
    if (disposed || document.hidden) return;
    const last = replies.at(-1);
    if (last && !last.mine) {
      // Leave the preview and composer responsive. The next poll retries a failed read.
      void act({ kind: 'pet', tz: zone(), open: true, lang: lang() }).catch(() => {});
    }
    changed(last?.id);
  }

  async function give() {
    const chosen = naming.trim().replace(/^@/, '');
    if (busy || !/^[A-Za-z0-9_]{3,20}$/.test(chosen)) { issue = problem('name-shape'); return; }
    busy = true;
    issue = '';
    try {
      const answer = await act({ kind: 'petname', name: chosen, tz: zone(), lang: lang() });
      view = answer.state;
      messages = [...messages, ...answer.messages];
      void displayed(answer.messages);
      void tick().then(() => { bottom(); input?.focus(); });
    } catch (error) { fail(error); }
    finally { busy = false; }
  }

  async function feed() {
    if (busy || !pet?.can_feed) return;
    busy = true;
    issue = '';
    eating = true;
    setTimeout(() => eating = false, 2200);
    try {
      typing = true;
      const answer = await act({ kind: 'petfeed', tz: zone(), lang: lang() });
      view = answer.state;
      messages = [...messages, ...answer.messages];
      void displayed(answer.messages);
      void tick().then(() => { bottom(); input?.focus(); });
    } catch (error) { fail(error); void load(false); }
    finally { busy = false; typing = false; }
  }

  async function say() {
    const body = draft.trim();
    if (!ready) return;
    issue = '';
    const mine: PetMessage = { id: Number.MAX_SAFE_INTEGER, mine: true, body, kind: 'text', at: Math.floor(Date.now() / 1000) };
    messages = [...messages, mine];
    draft = '';
    typing = true;
    void tick().then(bottom);
    try {
      const answer = await act({ kind: 'petsay', body, tz: zone(), lang: lang() });
      if (disposed) return;
      messages = [...messages.filter(m => m !== mine), ...answer.messages];
      view = answer.state;
      if (answer.messages.length < 2) issue = format('{0} didn’t answer this time. Try again in a moment.', pet?.name ?? '');
      void displayed(answer.messages);
    } catch (error) {
      if (disposed) return;
      messages = messages.filter(m => m !== mine);
      if (error === 'unconfirmed') { await history().catch(() => {}); }
      else if (!draft) draft = body;
      fail(error);
      void load(false);
    } finally {
      typing = false;
      void tick().then(() => { bottom(); input?.focus(); });
    }
  }

  /** Brings Orien `id` from home into Messages; this one goes home. */
  async function swap(id: number) {
    if (busy) return;
    busy = true;
    issue = '';
    try {
      const answer = await act({ kind: 'petactive', id });
      if (disposed) return;
      view = answer.state;
      messages = [];
      more = false;
      rewriting = undefined;
      if (answer.state.pet?.name) await history();
      changed(answer.state.pet?.last?.id);
    } catch (error) { fail(error); }
    finally { busy = false; }
  }

  /** Feeds one Orien living at home, from the same pantry. */
  async function feedHome(id: number) {
    if (busy) return;
    busy = true;
    issue = '';
    try { view = (await act({ kind: 'petfeed', id, tz: zone(), lang: lang() })).state; }
    catch (error) { fail(error); }
    finally { busy = false; }
  }

  async function forget() {
    if (busy) return;
    busy = true;
    try { view = await act({ kind: 'petforget' }); forgetting = false; rewriting = undefined; }
    catch (error) { fail(error); }
    finally { busy = false; }
  }

  // What it remembers is one document it keeps rewriting as you chat; the
  // owner can fix or remove anything in it. The Market keeps 6000 characters.
  const memory = $derived(remembered(pet?.memory ?? ''));
  const written = $derived(rewriting === undefined ? 0 : Array.from(rewriting.trim()).length);
  function rewrite() { rewriting = pet?.memory ?? ''; forgetting = false; }
  async function keep() {
    if (busy || rewriting === undefined || written > 6000) return;
    const text = rewriting.replace(/\r\n?/g, '\n').trim();
    if (text === (pet?.memory ?? '').trim()) { rewriting = undefined; return; }
    busy = true;
    issue = '';
    try { view = await act({ kind: 'petmemory', memory: text }); rewriting = undefined; }
    catch (error) { fail(error); }
    finally { busy = false; }
  }

  function key(event: KeyboardEvent) {
    if (submitOnEnter(event)) { event.preventDefault(); void say(); }
  }

  onMount(() => {
    if (closed) shut = true;
    void load();
    // Notes come in the morning, and its mood changes at midnight.
    const check = () => { if (!document.hidden && !typing && !busy) void load(); };
    const timer = setInterval(check, 30_000);
    document.addEventListener('visibilitychange', check);
    return () => {
      disposed = true;
      clearInterval(timer);
      document.removeEventListener('visibilitychange', check);
    };
  });

  const moods: Record<string, Label> = {
    fed: 'Happy, fed today', hungry: 'Hungry', missed: 'Hungry, missed you yesterday', sleepy: 'Sleepy without food', asleep: 'Asleep until fed',
  };
  function grows(p: Pet) {
    if (!p.next) return t('Already at the top');
    return p.next.days === 1 ? format('{0} after 1 more fed day', levelName(p.next.stage)) : format('{0} after {1} more fed days', levelName(p.next.stage), p.next.days);
  }
  function stamp(m: PetMessage, prior?: PetMessage) {
    const date = new Date(m.at * 1000);
    return !prior || new Date(prior.at * 1000).toDateString() !== date.toDateString() ? day.format(date) : '';
  }
</script>

{#snippet face(size = 30)}
  {#if pet}<PetAvatar {pet} {size} name={pet.name ?? undefined} standalone/>{:else}<Orien size={size * 120 / 150} egg="still"/>{/if}
{/snippet}

{#snippet panel(p: Pet)}
  <aside class:sheet={!wide}>
    <div class="portrait">
      <Orien seed={p.seed} stage={p.stage} evo={p.evo} mood={eating ? 'fed' : p.mood} eat={eating} hop={eating} {outfit} size={wide ? 190 : 210} label={p.name ?? undefined}/>
      <h2>{p.name}</h2>
      <small>{format('{0} Orien · day {1}', levelName(p.stage), p.fed_days)}{#if p.battle_level} · {format('Lv. {0}', p.battle_level)}{/if}{#if p.evo} · {format('Form {0}', p.evo + 1)}{/if}</small>
      {#if p.battle_level && p.next_xp != null}
        <span class="xp-bar" aria-label={format('Lv. {0}', p.battle_level)}><i style:width="{Math.min(100, Math.round((p.level_xp ?? 0) * 100 / p.next_xp))}%"></i></span>
      {/if}
    </div>
    {#if view?.home && (view.home.length || view.prices.rays?.egg != null)}
      <div class="house">
        <h3>{t('Your house')}<small>{format('{0}/{1} houses', view.house?.count ?? 1, view.house?.max ?? 4)} · {format('{0} of {1}', view.house?.used ?? view.home.length + 1, view.house?.size ?? 3)}</small></h3>
        <ul>
          {#each view.home as mate (mate.id)}
            <li>
              <span class="mate"><Orien seed={mate.seed} stage={mate.stage} evo={mate.evo} mood={mate.mood} outfit={mate.outfit} size={34} portrait label={mate.name ?? undefined}/></span>
              <span class="grow"><b>{mate.name ?? 'Orien'}</b><small>{levelName(mate.stage)}{#if mate.battle_level} · {format('Lv. {0}', mate.battle_level)}{/if} · {mate.fed_today ? t('Fed today') : t('Hungry')}</small></span>
              <span class="acts">
                <button class="action tiny" disabled={busy || !p.name} onclick={() => swap(mate.id)}>{t('Bring to Messages')}</button>
                {#if mate.can_feed && p.meals > 0}
                  <button class="action tiny" disabled={busy} onclick={() => feedHome(mate.id)}>{t('Feed')}</button>
                {/if}
              </span>
            </li>
          {/each}
          {#if view.prices.rays?.egg != null && payable}
            <li class="spot">
              <span class="mate"><Orien size={26} egg="still"/></span>
              <span class="grow"><b>{t('Adopt another Orien')}</b><small>{view.free ? t('Free') : price(view.prices.rays.egg)}</small></span>
              <span class="acts"><button class="action tiny" disabled={busy} onclick={() => paying = { item: 'adopt', meals: 0 }}>{t('Adopt')}</button></span>
            </li>
          {/if}
          {#if view.house?.price != null && (view.house.count ?? 1) < (view.house.max ?? 4)}
            <li class="spot">
              <span class="mate">🏠</span>
              <span class="grow"><b>{t('Add a house')}</b><small>{view.free ? t('Free') : price(view.house.price)} · {format('+{0} spots', 3)}</small></span>
              <span class="acts"><span class="dim">{view.house.count ?? 1}/{view.house.max ?? 4}</span></span>
            </li>
          {/if}
        </ul>
      </div>
    {/if}
    <dl>
      {#if shop}
        <div class="outfit"><dt>{t('Outfit')}</dt><dd>{worn.length ? list.format(worn.map(id => lookName(byId.get(id)!.label))) : t('Nothing on yet')}
          <button class="action tiny" onclick={() => { dressing = true; showing = false; }}><Shirt size={13}/>{t('Dress')}</button></dd></div>
      {/if}
      <div><dt>{t('Mood')}</dt><dd>{t(moods[p.mood] ?? 'Hungry')}</dd></div>
      <div><dt>{t('Next level')}</dt><dd>{grows(p)}</dd></div>
      <div><dt>{t('Pantry')}</dt><dd>{p.meals === 1 ? t('1 day of food') : format('{0} days of food', p.meals)}</dd></div>
      <div><dt>{t('Personality')}</dt><dd class="chip-row">{#each p.traits as value}<span class="ui-chip">{said(value)}</span>{/each}</dd></div>
      <div><dt>{t('Into')}</dt><dd class="chip-row">{#each p.likes as value}<span class="ui-chip">{said(value)}</span>{/each}</dd></div>
    </dl>
    <div class="food">
      <h3>{t('Buy food')}</h3>
      <div class="packs">
        {#each view?.prices.packs ?? [] as pack (pack.meals)}
          {@const packLabel = pack.meals === 1 ? t('1 day of food') : format('{0} days of food', pack.meals)}
          <button disabled={busy || p.meals + pack.meals > 400 || !payable || (!view?.free && pack.rays === undefined)}
            onclick={() => paying = { item: 'food', meals: pack.meals }}>
            <b>{#if packLabel.endsWith(' of food')}{packLabel.slice(0, -8)}<br/>of food{:else}{packLabel}{/if}</b><small>{view?.free ? t('Free')
              : rays && pack.rays !== undefined ? price(pack.rays) : t('Not available')}</small>
          </button>
        {/each}
      </div>
    </div>
    <div class="memory">
      <h3>{format('What {0} remembers', p.name ?? '')}
        {#if memory.length && rewriting === undefined}<button class="action tiny" disabled={busy} onclick={rewrite}>{t('Edit')}</button>{/if}</h3>
      {#if rewriting !== undefined}
        <textarea class="rewrite" bind:value={rewriting} dir="auto" rows={Math.max(6, rewriting.split('\n').length + 1)} spellcheck="true"
          aria-label={format('What {0} remembers', p.name ?? '')}></textarea>
        <p class="hint">{t('It keeps this up to date as you chat. Fix or remove anything here.')}{#if written > 5500}
          <span class:over={written > 6000}>{written}/6000</span>{/if}</p>
        <p class="confirm">
          <button class="action primary" disabled={busy || written > 6000} onclick={keep}>{t('Save')}</button>
          <button class="action" disabled={busy} onclick={() => rewriting = undefined}>{t('Cancel')}</button></p>
      {:else if memory.length}
        {#each memory as part, i (i)}
          {#if part.head}<h4 dir="auto">{part.head}</h4>{/if}
          {#if part.lines.length}<ul class:open={!part.head}>{#each part.lines as line}<li dir="auto">{line}</li>{/each}</ul>{/if}
        {/each}
        {#if p.memory_at}<p class="when">{format('Updated {0}', ago(p.memory_at, shown))}</p>{/if}
        {#if forgetting}
          <p class="confirm">{format('{0} forgets everything about you and your chats so far. This can’t be undone.', p.name ?? '')}
            <button class="action danger" disabled={busy} onclick={() => forget()}>{t('Forget everything')}</button>
            <button class="action" onclick={() => forgetting = false}>{t('Cancel')}</button></p>
        {:else}
          <button class="action quiet" onclick={() => forgetting = true}>{t('Forget everything')}</button>
        {/if}
      {:else}
        <p class="none">{t('Nothing yet. Tell it about yourself and it remembers.')}</p>
      {/if}
    </div>
    <p class="fine">{t('Oriens are AI. Chats stay between you and your Orien, and only what it remembers is kept. It never shares them in the group chat.')}</p>
  </aside>
{/snippet}

<section class="pet" bind:clientWidth={width}>
  <div class="heading">
    {#if narrow}<button class="icon" aria-label={t('Back')} onclick={back}><Back size={17}/></button>{/if}
    <div class="who">
      <span class="avatar">{@render face(34)}</span>
      <span>
        <strong>{pet?.name ?? t('Adopt an Orien')}</strong>
        <small>{pet?.name ? levelName(pet.stage) + ' · ' + t(moods[pet.mood] ?? 'Hungry') : t('Your own AI friend')}</small>
      </span>
    </div>
    {#if pet?.name && shop}
      <button class="icon" aria-pressed={dressing} aria-label={format('Dress {0}', pet.name)} title={format('Dress {0}', pet.name)}
        onclick={() => { dressing = !dressing; showing = false; }}><Shirt size={17}/></button>
    {/if}
    {#if pet?.name && !wide && !dressing}
      <button class="icon" aria-pressed={showing} aria-label={t('About your Orien')} title={t('About your Orien')} onclick={() => showing = !showing}><Info size={17}/></button>
    {/if}
  </div>

  {#if !view && !shut}
    <div class="center"><p class="dim">{t(issue ? 'Not available' : 'Loading…')}</p>
      {#if issue}<p class="dim">{tr(issue)}</p><button class="action" onclick={() => { issue = ''; void load(); }}>{t('Try again')}</button>{/if}</div>
  {:else if shut || !pet}
    <!-- The egg, before adopting. -->
    <div class="center adopt">
      <Orien size={170} egg="idle"/>
      <h2>{t('Adopt an Orien')}</h2>
      <p class="lead">{t('A little friend that lives in your Messages. It hatches with its own look and personality, gets to know you, and remembers what you tell it.')}</p>
      <ul class="facts">
        <li><b>{price(rays?.adopt ?? 10)}</b><span>{t('Includes 3 days of food')}</span></li>
        <li><b>{perDay(rays?.meal ?? 1)}</b><span>{t('Feed it once a day to chat that day')}</span></li>
        <li><b>{t('Never dies')}</b><span>{t('Without food it just gets sleepy, until you come back')}</span></li>
      </ul>
      {#if shut}
        <p class="dim">{t('Adopting opens soon.')}</p>
      {:else if payable}
        <button class="action primary big" onclick={() => paying = { item: 'adopt', meals: 3 }}>{t('Adopt an Orien')}</button>
      {:else if view}
        <p class="dim">{t('Adopting isn’t open yet. Try again soon.')}</p>
      {/if}
      {#if issue}<p class="alert" role="alert">{tr(issue)}</p>{/if}
    </div>
  {:else if hatching || !pet.name}
    <!-- Hatching, then its name. -->
    <div class="center hatch">
      {#if hatching && hatching !== 'born'}
        <Orien size={170} egg={hatching}/>
        <h2>{t('Hatching…')}</h2>
      {:else}
        <span class="born"><Orien seed={pet.seed} stage={pet.stage} evo={pet.evo} mood="fed" {outfit} size={210}/></span>
        <h2>{t('It hatched!')}</h2>
        <p class="lead">{t('Give it a name nobody else has. People can @mention it in the group chat.')}</p>
        <form class="name" onsubmit={event => { event.preventDefault(); void give(); }}>
          <span>@</span>
          <input bind:value={naming} maxlength="21" autocomplete="off" spellcheck="false" aria-label={t('Name')} placeholder={t('Name')}/>
          <button class="action primary" disabled={busy || naming.trim().length < 3}>{t('Name it')}</button>
        </form>
        {#if issue}<p class="alert" role="alert">{tr(issue)}</p>{/if}
      {/if}
    </div>
  {:else}
    <div class="body" class:wide class:dressing={dressing && !!shop}>
      {#if dressing && shop}
        <Wardrobe {pet} {shop} {wide} done={() => dressing = false} {dressed}/>
      {:else if !wide && showing}
        {@render panel(pet)}
      {:else}
        <div class="chat">
          <div class="transcript" bind:this={log} role="log" aria-label={pet.name}>
            {#if more}<button class="action older" onclick={() => history(messages[0]?.id).catch(fail)}>{t('Show more')}</button>{/if}
            {#each messages as message, i (message.id)}
              {@const prior = messages[i - 1]}
              {@const date = stamp(message, prior)}
              {@const same = !date && prior && prior.mine === message.mine && message.at - prior.at < 180}
              {#if date}<div class="day">{date}</div>{/if}
              {@const skin = message.mine ? myBubble : undefined}
              <article class:own={message.mine} class:same>
                {#if !message.mine}<span class="face">{#if !same}{@render face(28)}{/if}</span>
                {:else if shop?.you}<span class="face">{#if !same}<Avatar name={shop.you.name} id={shop.you.id} file={shop.you.picture} look={shop.shop?.worn ?? shop.you.look} load={shop.picture} size={28}/>{/if}</span>{/if}
                <div class="bubble {skin?.class ?? ''}" class:skin={!!skin} style={skin?.style} dir="auto">{#if skin?.rain}<Rain cell={10} under/>{/if}{message.kind === 'note' ? said(message.body) : message.body}<time>{clock.format(new Date(message.at * 1000))}</time></div>
              </article>
            {:else}
              <div class="dim empty">{t('Say hi.')}</div>
            {/each}
            {#if typing}
              <article class="typing"><span class="face">{@render face(28)}</span><div class="bubble"><i></i><i></i><i></i></div></article>
            {/if}
          </div>
          <footer>
            {#if issue}<p class="alert" role="alert">{tr(issue)} <button class="action" onclick={() => issue = ''}>{t('Close')}</button></p>{/if}
            {#if pet.chat && pet.dozing}
              <p class="bar">{t('Every Orien is napping until 00:00 UTC after a very busy day.')}</p>
            {:else if pet.chat && pet.said >= pet.limit}
              <p class="bar">{t('Your Orien needs a break. Talk again tomorrow.')}</p>
            {:else if pet.chat}
              <div class="editor">
                <textarea bind:this={input} bind:value={draft} rows="1" aria-label={t('Message')} placeholder={format('Message {0}', pet.name)}
                  onkeydown={key}></textarea>
                {#if count > 400}<small class:over={count > 500}>{count}/500</small>{/if}
                <button class="send" aria-label={t('Send')} title={t('Send') + ' (↵)'} disabled={!ready}
                  onpointerdown={event => event.preventDefault()} onclick={say}><Up size={17}/></button>
              </div>
            {:else}
              <div class="feedbar">
                <span>{pet.meals ? format('{0} hasn’t eaten today. Feed it to chat.', pet.name)
                  : format('{0} hasn’t eaten today, and the pantry is empty.', pet.name)}</span>
                {#if pet.can_feed}
                  <button class="action primary" disabled={busy} onclick={feed}>{format('Feed {0}', pet.name)}</button>
                {:else if pet.full}
                  <span class="dim">{t('It only just ate. Try again a bit later.')}</span>
                {:else if payable}
                  <button class="action primary" disabled={busy} onclick={() => paying = { item: 'food', meals: 7 }}>{t('Buy food')}</button>
                {/if}
              </div>
            {/if}
          </footer>
        </div>
        {#if wide}{@render panel(pet)}{/if}
      {/if}
    </div>
  {/if}
</section>

{#if paying && view}
  <PetPay item={paying.item} meals={paying.meals} offer={view} {act} close={() => paying = undefined} done={adopted}/>
{/if}

<style>
  section { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  .heading, .who { display: flex; gap: 10px; align-items: center; }
  .heading { padding: 0 22px; min-height: 65px; border-bottom: 1px solid var(--stroke); }
  .who { flex: 1; min-width: 0; }
  .who > span:last-child { min-width: 0; }
  /* The egg or the Orien stands free at full size, no circle. */
  .avatar { display: grid; place-items: center; width: 34px; height: 34px; flex: none; }
  .who strong, .who small { display: block; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .who strong { font-size: calc(14px * var(--chat-text, 1)); letter-spacing: -.018em; font-weight: 550; }
  small, .dim { font-size: calc(11.5px * var(--chat-text, 1)); color: var(--dim); }
  /* Centred, but a short window scrolls from the top instead of cutting off the egg. */
  .center { flex: 1; min-height: 0; overflow: auto; display: flex; flex-direction: column; align-items: center;
    gap: 12px; padding: 30px clamp(22px, 4vw, 56px); text-align: center; }
  .center > :global(:first-child) { margin-top: auto; }
  .center > :global(:last-child) { margin-bottom: auto; }
  .center h2 { font-size: calc(22px * var(--chat-text, 1)); font-weight: 600; letter-spacing: -.03em; margin: 4px 0 0; }
  .lead { max-width: 430px; color: var(--quiet); font-size: calc(13.5px * var(--chat-text, 1)); line-height: 1.55; margin: 0; }
  /* Three facts in a column of hairlines, edge to edge across it. */
  .facts { list-style: none; margin: 8px 0 6px; padding: 0; width: min(430px, 100%); border-top: 1px solid var(--divider); }
  .facts li { display: flex; align-items: baseline; gap: 14px; padding: 11px 2px; border-bottom: 1px solid var(--divider); text-align: left; font-size: calc(13px * var(--chat-text, 1)); }
  .facts b { flex: none; width: 132px; font-weight: 600; }
  .facts span { color: var(--quiet); }
  .big { min-height: 40px; padding: 0 22px; font-size: calc(14px * var(--chat-text, 1)); }
  .alert { max-width: 430px; padding: 10px 14px; border-radius: 12px; background: var(--surface); border: 1px solid var(--stroke);
    line-height: 1.5; color: var(--ink); font-size: calc(12.5px * var(--chat-text, 1)); text-align: left; }
  .born { animation: born .6s cubic-bezier(.3, 1.5, .5, 1); }
  @keyframes born { from { transform: scale(.2); opacity: 0; } }
  .name { display: flex; align-items: center; gap: 6px; width: min(360px, 100%); padding: 5px 5px 5px 14px; border: 1px solid var(--stroke);
    border-radius: 12px; background: var(--panel); }
  .name:focus-within { border-color: var(--accent); }
  .name > span { color: var(--dim); font-size: calc(14px * var(--chat-text, 1)); }
  .name input { flex: 1; min-width: 0; font-size: calc(14px * var(--chat-text, 1)); color: var(--ink); outline: none; }
  .body { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); }
  .body.wide { grid-template-columns: minmax(0, 1fr) clamp(270px, 28%, 330px); }
  .body.dressing { display: flex; flex-direction: column; }
  .chat { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  .transcript { flex: 1; min-height: 0; overflow: auto; padding: 0 clamp(18px, 2.2vw, 46px) 10px; }
  .older { display: block; margin: 14px auto 0; }
  .day { display: flex; gap: 10px; align-items: center; justify-content: center; font-size: calc(11.5px * var(--chat-text, 1)); color: var(--dim); margin: 20px 0 12px; }
  .day::before, .day::after { content: ''; height: 1px; background: var(--divider); flex: 1; }
  .empty { text-align: center; margin: 40px 0; }
  article { display: flex; gap: 9px; align-items: flex-start; margin-top: 15px; }
  article.same { margin-top: 4px; }
  .face { width: 28px; height: 28px; flex: none; display: grid; place-items: center; }
  .bubble { max-width: min(76%, 640px); border-radius: 5px 15px 15px; padding: 10px 13px; font-size: calc(13.5px * var(--chat-text, 1));
    line-height: 1.5; color: var(--ink); white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; -webkit-user-select: text; }
  .bubble:not(.skin) { background: var(--surface); }
  .own { flex-direction: row-reverse; }
  .own .bubble { border-radius: 15px 5px 15px 15px; position: relative; isolation: isolate; }
  .own .bubble:not(.skin) { background: var(--selected); }
  .own .bubble:not(.skin)::before { content: ''; background: var(--accent); opacity: .14; border-radius: inherit; position: absolute; inset: 0; z-index: -1; }
  time { display: inline-block; margin-left: 9px; font-size: calc(10.5px * var(--chat-text, 1)); color: var(--dim); white-space: nowrap; }
  .typing .bubble { display: flex; gap: 4px; padding: 14px 14px; }
  .typing i { width: 6px; height: 6px; border-radius: 50%; background: var(--dim); animation: dot 1.2s ease-in-out infinite; }
  .typing i:nth-child(2) { animation-delay: .15s; }
  .typing i:nth-child(3) { animation-delay: .3s; }
  @keyframes dot { 30% { transform: translateY(-4px); opacity: .5; } }
  footer { padding: 14px 20px 18px; }
  footer .alert { margin: 0 auto 9px; text-align: center; max-width: none; }
  .bar { color: var(--dim); font-size: calc(12.5px * var(--chat-text, 1)); text-align: center; margin: 4px 0; }
  .editor { display: flex; align-items: end; gap: 7px; padding: 8px 9px 8px 14px; background: var(--panel); border: 1px solid var(--stroke); border-radius: 13px; }
  .editor:focus-within { border-color: var(--accent); }
  textarea { flex: 1; background: transparent; outline: none; border: none; font: inherit; font-size: calc(13.5px * var(--chat-text, 1)); line-height: calc(20px * var(--chat-text, 1));
    color: var(--ink); min-width: 0; padding: 5px 0; margin: 0; max-height: calc(130px * var(--chat-text, 1)); resize: none; field-sizing: content; }
  textarea::placeholder { color: var(--dim); }
  .send { display: grid; place-items: center; height: 30px; width: 30px; border-radius: 50%; color: var(--background); background: var(--ink); flex: none; }
  .send:disabled { color: var(--dim); background: var(--selected); opacity: 1; }
  .editor small { line-height: 30px; }
  .editor .over { color: var(--ink); }
  /* Unfed: a bar to feed it instead of the message box. */
  .feedbar { display: flex; align-items: center; justify-content: space-between; gap: 14px; flex-wrap: wrap; padding: 10px 10px 10px 16px;
    border: 1px solid var(--stroke); border-radius: 13px; background: var(--panel); font-size: calc(13px * var(--chat-text, 1)); color: var(--quiet); }
  /* The side: its portrait, then hairlines edge to edge across the column. */
  /* About your Orien, not the chat: always at its own size. */
  aside { --chat-text: 1; --gutter: 22px; border-left: 1px solid var(--stroke); overflow: auto; min-height: 0; padding-bottom: 20px; }
  aside.sheet { border-left: 0; }
  .portrait { display: flex; flex-direction: column; align-items: center; gap: 2px; padding: 18px var(--gutter) 16px; }
  .portrait h2 { font-size: calc(18px * var(--chat-text, 1)); font-weight: 600; letter-spacing: -.02em; margin: 2px 0 0; }
  .xp-bar { display: block; width: 120px; height: 5px; margin-top: 6px; border-radius: 999px; background: var(--stroke); overflow: hidden; }
  .xp-bar i { display: block; height: 100%; border-radius: inherit; background: linear-gradient(90deg, #b9a6ff, #ffcf6a); transition: width .35s ease; }
  dl { margin: 0; border-top: 1px solid var(--divider); }
  dl div { display: flex; justify-content: space-between; gap: 14px; padding: 10px var(--gutter); border-bottom: 1px solid var(--divider); font-size: calc(12.5px * var(--chat-text, 1)); }
  dt { color: var(--dim); flex: none; }
  dd.chip-row { justify-content: flex-end; gap: 4px; }
  dd { margin: 0; text-align: right; color: var(--ink); }
  .outfit { align-items: flex-start; }
  .outfit dd { display: flex; flex-direction: column; align-items: flex-end; gap: 7px; }
  .outfit .action { gap: 5px; }
  h3 { display: flex; justify-content: space-between; align-items: baseline; font-size: calc(12px * var(--chat-text, 1)); font-weight: 600; color: var(--quiet);
    margin: 0; padding: 16px var(--gutter) 9px; }
  .packs { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); border-top: 1px solid var(--divider); border-bottom: 1px solid var(--divider); }
  .packs button { display: grid; gap: 2px; padding: 10px 6px; text-align: center; }
  .packs button + button { border-left: 1px solid var(--divider); }
  .packs button:hover:not(:disabled) { background: var(--surface); }
  .packs b { font-size: calc(12.5px * var(--chat-text, 1)); font-weight: 600; }
  .packs b, .packs small { text-wrap: balance; }
  ul { list-style: none; margin: 0; padding: 0; border-top: 1px solid var(--divider); }
  /* Your house: the others at home, one hairline row each. */
  .house li:last-child { border-bottom: 0; }
  .house li { display: grid; grid-template-columns: 34px minmax(0, 1fr); align-items: center; column-gap: 10px; row-gap: 7px; padding: 9px 16px 10px var(--gutter); border-bottom: 1px solid var(--divider); font-size: calc(12.5px * var(--chat-text, 1)); }
  .house .acts { grid-column: 2; display: flex; flex-wrap: wrap; gap: 6px; }
  .house .mate { width: 34px; height: 34px; display: grid; place-items: center; flex: none; }
  .house .grow { flex: 1; min-width: 0; display: grid; }
  .house .grow b { font-weight: 560; overflow-wrap: anywhere; }
  .house .grow small { font-size: calc(11.5px * var(--chat-text, 1)); }
  /* What it remembers: its own headings as small labels, each point a
     hairline row edge to edge, the text keeping the column's padding. */
  .memory h3 { align-items: center; min-height: 24px; box-sizing: content-box; }
  .memory h3 .action { margin: -4px 0; }
  .memory h4 { margin: 0; padding: 12px var(--gutter) 6px; font-size: calc(11px * var(--chat-text, 1)); font-weight: 600; letter-spacing: .02em; color: var(--dim);
    overflow-wrap: anywhere; }
  .memory h3 + h4 { padding-top: 2px; }
  .memory li { padding: 8px var(--gutter); border-bottom: 1px solid var(--divider); font-size: calc(12.5px * var(--chat-text, 1)); line-height: 1.45; color: var(--ink);
    overflow-wrap: anywhere; user-select: text; -webkit-user-select: text; }
  .memory ul + ul.open { border-top: 0; }
  .when { margin: 0; padding: 8px var(--gutter) 0; font-size: calc(11.5px * var(--chat-text, 1)); color: var(--dim); }
  .memory > .action { margin: 12px var(--gutter) 0; }
  /* Editing: the same column, a plain field between two hairlines. */
  .memory .rewrite { display: block; box-sizing: border-box; width: 100%; max-height: none; min-height: 140px; padding: 10px var(--gutter);
    border-top: 1px solid var(--divider); border-bottom: 1px solid var(--divider); font-size: calc(12.5px * var(--chat-text, 1)); line-height: 1.5; }
  .memory .rewrite:focus { border-bottom-color: var(--accent); }
  .hint { margin: 0; padding: 8px var(--gutter) 0; font-size: calc(11.5px * var(--chat-text, 1)); line-height: 1.45; color: var(--dim); }
  .hint span { margin-left: 6px; white-space: nowrap; }
  .hint .over { color: var(--ink); font-weight: 600; }
  .none, .confirm, .fine { padding: 0 var(--gutter); font-size: calc(12px * var(--chat-text, 1)); color: var(--dim); line-height: 1.5; }
  .none { padding-top: 10px; border-top: 1px solid var(--divider); }
  .confirm { padding-top: 12px; display: flex; flex-wrap: wrap; gap: 8px; align-items: center; color: var(--quiet); }
  .fine { margin-top: 18px; }
  @media (max-width: 800px) {
    .heading { padding: 0 8px; gap: 4px; }
    footer { padding: 10px; }
    .transcript { padding: 0 10px 8px; }
  }
  @media (prefers-reduced-motion: reduce) { .typing i, .born { animation: none; } }
</style>
