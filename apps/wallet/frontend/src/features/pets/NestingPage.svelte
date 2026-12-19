<script lang="ts">
  import { onMount } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Plus from '@lucide/svelte/icons/plus';
  import Equal from '@lucide/svelte/icons/equal';
  import Check from '@lucide/svelte/icons/check';
  import Heart from '@lucide/svelte/icons/heart';
  import Clock from '@lucide/svelte/icons/clock';
  import Info from '@lucide/svelte/icons/info';
  import Users from '@lucide/svelte/icons/users';
  import Orien from '../pets/Orien.svelte';
  import type { Evo, Stage } from '../pets/orien.ts';
  import type { Outfit } from '../pets/outfits.ts';
  import { zone, type PetState } from '../../services/pets.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Act } from '../../services/messages.ts';
  import Ray from '../../components/Ray.svelte';

  type Egg = { id: number; seed: number; parent_a: number; parent_b: number; created: number; hatch_at: number; ready: boolean;
    parent_a_name?: string | null; parent_b_name?: string | null };
  type NestRequest = {
    id: number; direction: 'sent' | 'received'; from_owner: number; from_orien: number; to_owner: number; to_orien: number; status: string; expires: number;
    from_name?: string | null; to_name?: string | null; from_orien_name?: string | null; to_orien_name?: string | null;
  };
  /** What the Market knows about one of your Oriens as a parent. An older Market sends none. */
  type ParentFacts = {
    id: number; nests_done: number; nests_left: number; cost: number | null; rest_until: number;
    fed_days: number; fed_today: boolean; ready: boolean; why: string | null;
  };
  type NestInfo = {
    eggs: Egg[];
    requests: NestRequest[];
    setting: 'anyone' | 'following' | 'nobody';
    houses: { count: number; max: number; size: number; used: number; price: number | null };
    costs: number[];
    per_house: number;
    parents?: ParentFacts[];
    free_spots?: number;
    rays?: number;
    /** Nesting costs this account nothing. */
    free?: boolean;
    /** Why this account can't pay in Rays right now, when it can't. */
    pay_blocked?: string | null;
  };
  type SimpleOrien = { id: number; name: string | null; seed: number; stage: Stage; evo?: Evo; outfit?: Outfit | null; fed_days?: number; fed_today?: boolean };
  /** Where a message belongs on the page, so it shows next to what caused it. */
  type Spot = 'page' | 'start' | 'eggs' | 'twins';

  const NEST_COSTS = [30, 45, 70, 100, 150];
  const MIN_FED_DAYS = 7;
  const MAX_NESTS = 5;
  const PRIVACY: { key: NestInfo['setting']; label: string }[] = [
    { key: 'anyone', label: 'Anyone' },
    { key: 'following', label: 'People I follow' },
    { key: 'nobody', label: 'Nobody' },
  ];

  let { act, close, changed, touch = false }: {
    act: Act;
    close: () => void;
    changed?: () => void;
    touch?: boolean;
  } = $props();

  const { settings } = display();
  let info = $state<NestInfo | null>(null);
  let petView = $state<PetState | null>(null);
  let a = $state<number>(0);
  let b = $state<number>(0);
  let busy = $state(false);
  let ok = $state(false);
  let notice = $state('');
  let spot = $state<Spot>('page');
  let loaded = $state(false);
  let clock = $state(Math.floor(Date.now() / 1000));

  const oriens = $derived.by<SimpleOrien[]>(() => {
    if (!petView) return [];
    const list: SimpleOrien[] = [];
    if (petView.pet?.account != null) {
      list.push({
        id: petView.pet.account,
        name: petView.pet.name,
        seed: petView.pet.seed,
        stage: petView.pet.stage,
        evo: petView.pet.evo,
        outfit: petView.pet.outfit,
        fed_days: petView.pet.fed_days,
        fed_today: petView.pet.fed_today,
      });
    }
    for (const h of petView.home ?? []) {
      list.push({
        id: h.id, name: h.name, seed: h.seed, stage: h.stage, evo: h.evo,
        outfit: h.outfit, fed_days: h.fed_days, fed_today: h.fed_today,
      });
    }
    return list;
  });

  const parentA = $derived(oriens.find(o => o.id === a) ?? null);
  const parentB = $derived(oriens.find(o => o.id === b) ?? null);
  const facts = $derived(new Map((info?.parents ?? []).map(p => [p.id, p])));
  const nameOf = (o: SimpleOrien | null | undefined) => o?.name ?? 'Orien';

  /** Whether an Orien can nest now, and the one plain reason when it can't. The Market's word wins;
   *  without it, the two rules this page can see for itself. */
  function standing(o: SimpleOrien): { ready: boolean; why: string | null; cost: number | null; nest: number | null } {
    const f = facts.get(o.id);
    if (f) return { ready: f.ready, why: f.why, cost: f.cost, nest: f.nests_done < MAX_NESTS ? f.nests_done + 1 : null };
    const days = o.fed_days ?? MIN_FED_DAYS;
    if (days < MIN_FED_DAYS) return { ready: false, why: `Needs ${MIN_FED_DAYS} fed days (${days} so far)`, cost: null, nest: null };
    if (o.fed_today === false) return { ready: false, why: 'Feed it today first', cost: null, nest: null };
    return { ready: true, why: null, cost: null, nest: null };
  }

  const readyCount = $derived(oriens.filter(o => standing(o).ready).length);
  const costA = $derived(parentA ? standing(parentA).cost : null);
  const costB = $derived(parentB ? standing(parentB).cost : null);
  const free = $derived(info?.free === true);
  const total = $derived(free ? 0 : costA != null && costB != null ? costA + costB : null);
  const rays = $derived(info?.rays ?? petView?.rays?.balance ?? null);
  const freeSpots = $derived(info
    ? info.free_spots ?? Math.max(0, info.houses.size - info.houses.used - info.eggs.length)
    : null);
  /** Why Start is off, in the order someone would fix it. Empty when it can go. */
  const blocked = $derived.by(() => {
    if (!a || !b) return a ? 'Pick a second parent above.' : 'Pick two parents above.';
    if (freeSpots === 0) return 'No free spot in your houses. Get another house first (Your Houses, in the village).';
    if (!free && info?.pay_blocked) return `You can’t pay with Rays yet: ${info.pay_blocked}.`;
    if (total != null && rays != null && rays < total) return `You need ${total} Rays and have ${rays}.`;
    return '';
  });

  async function invokeMarket(method: 'GET' | 'POST', path: string, body?: unknown) {
    const invoke = (window as any).__TAURI__?.core?.invoke;
    if (!invoke) throw new Error('Nesting requires the Orien Wallet app.');
    return await invoke('market_call', { method, path, body: body ?? null });
  }

  async function load() {
    try {
      const [pv, ni] = await Promise.all([
        act({ kind: 'pet', tz: zone(), open: false, lang: settings.language }),
        invokeMarket('GET', '/pets/nest') as Promise<NestInfo>,
      ]);
      petView = pv;
      info = ni;
      // A parent that has just nested rests; it steps out of the pair.
      if (a && !oriens.some(o => o.id === a && standing(o).ready)) a = 0;
      if (b && !oriens.some(o => o.id === b && standing(o).ready)) b = 0;
      if (!a && b) { a = b; b = 0; }
      loaded = true;
    } catch (e: any) {
      say('page', false, String(e?.message ?? e));
    }
  }

  onMount(() => {
    void load();
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') close(); };
    addEventListener('keydown', key);
    // The countdowns on waiting eggs.
    const tick = setInterval(() => clock = Math.floor(Date.now() / 1000), 30_000);
    return () => { removeEventListener('keydown', key); clearInterval(tick); };
  });

  function say(where: Spot, good: boolean, text: string) { spot = where; ok = good; notice = text; }

  /** Tap an Orien to put it in the pair; tap it again to take it out. A third tap swaps the second parent. */
  function pick(o: SimpleOrien) {
    if (busy || !standing(o).ready) return;
    if (a === o.id) { a = b; b = 0; }
    else if (b === o.id) b = 0;
    else if (!a) a = o.id;
    else b = o.id;
    if (spot === 'start') notice = '';
  }

  async function pair() {
    if (!a || !b || a === b || busy) return;
    busy = true; notice = ''; ok = false;
    try {
      await invokeMarket('POST', '/pets/nest', { a, b });
      a = 0; b = 0;
      await load();
      say('start', true, 'Egg started! It’s waiting under “Your eggs” and hatches in 24 hours.');
      changed?.();
    } catch (e: any) {
      say('start', false, String(e?.message ?? e));
    } finally { busy = false; }
  }

  async function hatch(id: number) {
    if (busy) return;
    busy = true; notice = ''; ok = false;
    try {
      await invokeMarket('POST', `/pets/eggs/${id}/hatch`, {});
      await load();
      say('eggs', true, 'Your new Orien hatched and moved into your houses!');
      changed?.();
    } catch (e: any) {
      say('eggs', false, String(e?.message ?? e));
    } finally { busy = false; }
  }

  async function respond(id: number, action: 'accept' | 'decline') {
    if (busy) return;
    busy = true; notice = ''; ok = false;
    try {
      await invokeMarket('POST', `/pets/nest/requests/${id}/${action}`, {});
      await load();
      if (action === 'accept') say('eggs', true, 'Twin eggs started! Yours hatches in 24 hours.');
      else say('twins', true, 'Request declined.');
      changed?.();
    } catch (e: any) {
      say('twins', false, String(e?.message ?? e));
    } finally { busy = false; }
  }

  async function setSetting(setting: 'anyone' | 'following' | 'nobody') {
    if (busy || info?.setting === setting) return;
    busy = true; notice = ''; ok = false;
    try {
      await invokeMarket('POST', '/pets/nest/setting', { setting });
      if (info) info = { ...info, setting };
      say('twins', true, 'Saved.');
    } catch (e: any) {
      say('twins', false, String(e?.message ?? e));
    } finally { busy = false; }
  }

  const span = (secs: number) => {
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    return h > 0 ? `${h}h ${m}m` : `${Math.max(1, m)}m`;
  };
  const timeLeft = (hatchAt: number) => {
    const secs = Math.max(0, hatchAt - clock);
    return secs === 0 ? 'Ready to hatch!' : `${span(secs)} left`;
  };
  /** How far along an egg is, 0 to 1. */
  const grown = (egg: Egg) => {
    const whole = Math.max(1, egg.hatch_at - egg.created);
    return Math.min(1, Math.max(0, (clock - egg.created) / whole));
  };
  const mine = (id: number) => oriens.find(o => o.id === id);
  /** A parent's name for an egg: yours by your own list, a friend's by the Market's word when it is a real name. */
  const parentName = (id: number, sent?: string | null) => {
    const own = mine(id);
    if (own) return nameOf(own);
    return sent && !/^orien_\d+(_\d+)?$/.test(sent) ? sent : 'another Orien';
  };
</script>

{#snippet message(where: Spot)}
  {#if notice && spot === where}
    <p class="result" class:ok role="status">
      {#if ok}<Check size={17}/>{:else}<Info size={17}/>{/if}<span>{notice}</span>
    </p>
  {/if}
{/snippet}

<section class="nest-page" class:touch aria-label="Nesting">
  <div class="veil"></div>
  <div class="sheet">
    {#if touch}
      <!-- A phone's own top bar, as the adventure has: back to the village. -->
      <div class="navbar">
        <button class="icon leave" aria-label="Back" onclick={close}><ChevronLeft size={26}/></button>
        <h2>Nesting</h2>
      </div>
    {:else}
      <header>
        <span class="crest"><Heart size={20}/></span>
        <div class="title">
          <h2>Nesting</h2>
          <p>Pair two of your Oriens to get an egg. A day later it hatches into a new Orien that lives in your houses.</p>
        </div>
        <button class="icon close" aria-label="Close" title="Close" onclick={close}><X size={18}/></button>
      </header>
    {/if}

    <div class="scroll">
      <!-- How it works: the whole thing in three lines, before anything asks for a tap. -->
      <p class="eyebrow">How nesting works</p>
      <ol class="how" aria-label="How nesting works">
        <li>
          <span class="num">1</span>
          <div><b>Pick two parents</b><p>Each must be Local level or higher (fed on {MIN_FED_DAYS} days) and fed today.</p></div>
        </li>
        <li>
          <span class="num">2</span>
          <div><b>Start the nest</b><p>You pay Rays for each parent: {NEST_COSTS[0]} for its first nest, then {NEST_COSTS.slice(1).join(', ')}.</p></div>
        </li>
        <li>
          <span class="num">3</span>
          <div><b>Hatch it in 24 hours</b><p>The egg becomes a new Orien with a mix of both parents’ looks.</p></div>
        </li>
      </ol>

      {@render message('page')}

      {#if !loaded}
        <div class="empty" role="status">
          {#if notice && spot === 'page'}
            <button class="btn" onclick={() => { notice = ''; void load(); }}>Try again</button>
          {:else}Loading…{/if}
        </div>
      {:else}
        <div class="body">
          <div class="main">
            <!-- Step 1 -->
            <section class="panel" aria-labelledby="nest-s1">
              <div class="step-head">
                <span class="num">1</span>
                <div>
                  <h3 id="nest-s1">Pick two parents</h3>
                  <p>Tap two Oriens. {readyCount} of your {oriens.length} can nest right now.</p>
                </div>
              </div>
              {#if oriens.length >= 2}
                <div class="roster">
                  {#each oriens as o (o.id)}
                    {@const st = standing(o)}
                    {@const on = o.id === a || o.id === b}
                    <button type="button" class="unit" class:on class:off={!st.ready} aria-pressed={on} aria-disabled={!st.ready}
                      onclick={() => pick(o)}>
                      {#if on}<span class="badge"><Check size={12}/>Parent {o.id === a ? 1 : 2}</span>{/if}
                      <Orien seed={o.seed} stage={o.stage} evo={o.evo ?? 0} outfit={o.outfit} size={76} portrait/>
                      <b>{nameOf(o)}</b>
                      <small class="lvl">{o.stage}</small>
                      {#if st.ready}
                        <span class="state good"><Check size={13}/>Ready{#if st.cost != null && !free}<i>·</i><Ray size={12}/>{st.cost}{/if}</span>
                        {#if st.nest}<small class="nth">Nest {st.nest} of {MAX_NESTS}</small>{/if}
                      {:else}
                        <span class="state wait">{st.why}</span>
                      {/if}
                    </button>
                  {/each}
                </div>
                <p class="fine"><Info size={14}/>Family can’t nest together (a parent with its child, or two siblings). After a nest, each parent rests for 3 days, and an Orien can nest {MAX_NESTS} times in its life.</p>
              {:else}
                <div class="lonely">
                  <Orien size={64} egg="idle"/>
                  <b>You need two Oriens to nest</b>
                  <p>Adopt another Orien in the village first. Once both are Local level and fed today, you can pair them here.</p>
                </div>
              {/if}
            </section>

            <!-- Step 2 -->
            <section class="panel" aria-labelledby="nest-s2">
              <div class="step-head">
                <span class="num">2</span>
                <div>
                  <h3 id="nest-s2">Start the nest</h3>
                  <p>Check the pair and what it costs, then start.</p>
                </div>
              </div>
              <div class="pairing">
                <div class="slot" class:filled={!!parentA}>
                  {#if parentA}
                    <Orien seed={parentA.seed} stage={parentA.stage} evo={parentA.evo ?? 0} outfit={parentA.outfit} size={84} portrait/>
                    <b>{nameOf(parentA)}</b>
                  {:else}<span class="ghost">1</span><b class="hint">First parent</b>{/if}
                </div>
                <span class="glyph"><Plus size={18}/></span>
                <div class="slot" class:filled={!!parentB}>
                  {#if parentB}
                    <Orien seed={parentB.seed} stage={parentB.stage} evo={parentB.evo ?? 0} outfit={parentB.outfit} size={84} portrait/>
                    <b>{nameOf(parentB)}</b>
                  {:else}<span class="ghost">2</span><b class="hint">Second parent</b>{/if}
                </div>
                <span class="glyph"><Equal size={18}/></span>
                <div class="slot filled egg">
                  <Orien size={62} egg="idle"/>
                  <b>One egg</b>
                </div>
              </div>
              <dl class="receipt">
                <div>
                  <dt>Cost</dt>
                  <dd>
                    {#if free}
                      Free
                    {:else if total != null}
                      <Ray size={14}/>{total} Rays
                      <small>{nameOf(parentA)} {costA} + {nameOf(parentB)} {costB}</small>
                    {:else}
                      <Ray size={14}/>{NEST_COSTS[0]} to {NEST_COSTS[NEST_COSTS.length - 1]} Rays per parent
                      <small>Less for an Orien’s first nests, more for later ones</small>
                    {/if}
                  </dd>
                </div>
                {#if rays != null}
                  <div><dt>You have</dt><dd><Ray size={14}/>{rays} Rays</dd></div>
                {/if}
                <div>
                  <dt>Room for the baby</dt>
                  <dd class:bad={freeSpots === 0}>
                    {#if freeSpots == null}…{:else if freeSpots === 0}No free spot{:else}{freeSpots} free {freeSpots === 1 ? 'spot' : 'spots'}{/if}
                    {#if info}<small>{info.houses.used} of {info.houses.size} spots used, in {info.houses.count} {info.houses.count === 1 ? 'house' : 'houses'}</small>{/if}
                  </dd>
                </div>
                <div><dt>Hatches</dt><dd><Clock size={14}/>24 hours after you start</dd></div>
              </dl>
              {@render message('start')}
              <div class="go">
                <button class="btn primary" disabled={busy || !!blocked} onclick={pair}>
                  <Heart size={16}/>{busy ? 'Starting…' : total ? `Start nesting · ${total} Rays` : 'Start nesting'}
                </button>
                {#if blocked}<span class="why">{blocked}</span>{/if}
              </div>
            </section>
          </div>

          <aside class="side">
            <!-- Step 3 -->
            <section class="panel" aria-labelledby="nest-s3">
              <div class="step-head">
                <span class="num">3</span>
                <div>
                  <h3 id="nest-s3">Your eggs</h3>
                  <p>Eggs wait here until they’re ready to hatch.</p>
                </div>
              </div>
              {@render message('eggs')}
              {#if info?.eggs.length}
                <ul class="eggs">
                  {#each info.eggs as egg (egg.id)}
                    {@const done = egg.ready || egg.hatch_at <= clock}
                    <li class:done>
                      <Orien size={46} egg={done ? 'w2' : 'idle'}/>
                      <span class="grow">
                        <b>{done ? 'Ready to hatch!' : timeLeft(egg.hatch_at)}</b>
                        <small>From {parentName(egg.parent_a, egg.parent_a_name)} and {parentName(egg.parent_b, egg.parent_b_name)}</small>
                        {#if !done}<span class="bar" aria-hidden="true"><i style:width="{Math.round(grown(egg) * 100)}%"></i></span>{/if}
                      </span>
                      {#if done}
                        <button class="btn primary small" disabled={busy} onclick={() => hatch(egg.id)}>Hatch</button>
                      {/if}
                    </li>
                  {/each}
                </ul>
              {:else}
                <p class="none">No eggs yet. Start a nest and your egg shows up here with a countdown.</p>
              {/if}
            </section>

            <section class="panel plain" aria-labelledby="nest-look">
              <h3 id="nest-look"><Sparkles size={16}/>What will the baby look like?</h3>
              <p>Its shape, eyes, mouth, ears, mark and tail each come from one of the two parents. Most often it’s the look you can see, but now and then a hidden look from further back in the family shows up.</p>
              <p>Every part also has a 1 in 100 chance of turning out <b>Starborn</b>, the rarest kind.</p>
            </section>

            <section class="panel plain" aria-labelledby="nest-twins">
              <h3 id="nest-twins"><Users size={16}/>Twin eggs with another player</h3>
              <p>Another player can ask to pair one of their Oriens with one of yours. If you accept, you each get an egg, and each of you pays only for your own Orien.</p>
              {@render message('twins')}
              {#if info?.requests.length}
                <ul class="asks">
                  {#each info.requests as r (r.id)}
                    {@const got = r.direction === 'received'}
                    {@const own = mine(got ? r.to_orien : r.from_orien)}
                    {@const price = own ? standing(own).cost : null}
                    <li>
                      <span class="grow">
                        {#if got}
                          <b>{r.from_name ?? 'A player'} asks to nest with {nameOf(own)}</b>
                          <small>Their Orien: {r.from_orien_name ?? `#${r.from_orien}`} · answer within {span(Math.max(60, r.expires - clock))}</small>
                        {:else}
                          <b>You asked {r.to_name ?? 'a player'} to nest with {nameOf(own)}</b>
                          <small>Waiting for their answer · {span(Math.max(60, r.expires - clock))} left</small>
                        {/if}
                      </span>
                      {#if got}
                        <span class="pair-btns">
                          <button class="btn primary small" disabled={busy} onclick={() => respond(r.id, 'accept')}>
                            Accept{#if price != null && !free}&nbsp;· {price} Rays{/if}
                          </button>
                          <button class="btn small" disabled={busy} onclick={() => respond(r.id, 'decline')}>Decline</button>
                        </span>
                      {/if}
                    </li>
                  {/each}
                </ul>
              {:else}
                <p class="none">Nobody has asked yet.</p>
              {/if}
              {#if info}
                <div class="privacy" role="group" aria-label="Who can ask you">
                  <span>Who can ask you</span>
                  <div class="seg">
                    {#each PRIVACY as opt (opt.key)}
                      <button type="button" class:on={info.setting === opt.key} aria-pressed={info.setting === opt.key}
                        disabled={busy} onclick={() => setSetting(opt.key)}>{opt.label}</button>
                    {/each}
                  </div>
                </div>
              {/if}
            </section>
          </aside>
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  /* A page of the Orienverse, as the adventure is: it takes the village's room and sits on the same glass,
     the village softened behind it. Steps are numbered, in the order they happen; panels are tinted, never grey. */
  .nest-page { --nest: #ff8fb0; --nest-ink: #4a2030; --good: #4fd8b8; --warn: #ffb35c;
    grid-row: 2; grid-column: 1; position: relative; z-index: 4; min-height: 0; margin-left: var(--inset, 0px);
    display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); container: nest / inline-size; color: var(--ink); }
  .veil { position: absolute; inset: 0; background: color-mix(in srgb, var(--background) 82%, transparent);
    -webkit-backdrop-filter: blur(12px) saturate(1.05); backdrop-filter: blur(12px) saturate(1.05); }
  .sheet { --gutter: clamp(18px, 2.4vw, 34px); position: relative; min-height: 0; display: grid; grid-template-rows: auto minmax(0, 1fr); overflow: hidden; }
  header { display: flex; align-items: flex-start; gap: 14px; padding: 18px var(--gutter) 16px; border-bottom: 1px solid var(--stroke); }
  .crest { flex: none; width: 38px; height: 38px; display: grid; place-items: center; border-radius: 11px; color: var(--nest-ink);
    background: linear-gradient(150deg, #fff0f4, #ffc6d6); }
  .title { flex: 1; min-width: 0; display: grid; gap: 4px; }
  h2 { margin: 0; font-size: 21px; line-height: 1.2; font-weight: 680; letter-spacing: -.028em; }
  .title p { margin: 0; color: var(--ink); opacity: .82; font-size: 14px; line-height: 1.45; max-width: 78ch; }
  .close { flex: none; width: 34px; height: 34px; border-radius: 50%; background: var(--surface); }

  .scroll { min-height: 0; overflow-y: auto; padding: 18px var(--gutter) 28px; display: grid; align-content: start; gap: 16px; }
  .scroll > * { width: 100%; max-width: 1180px; margin-inline: auto; }

  .num { flex: none; width: 26px; height: 26px; border-radius: 50%; display: grid; place-items: center; font-size: 13.5px; font-weight: 760;
    background: var(--nest); color: var(--nest-ink); font-variant-numeric: tabular-nums; }

  /* How it works */
  .eyebrow { margin: 0 0 -8px; font-size: 12.5px; font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: color-mix(in srgb, var(--nest) 70%, var(--ink)); }
  .how { list-style: none; margin-block: 0; padding: 0; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0;
    border: 1px solid color-mix(in srgb, var(--nest) 34%, var(--stroke)); border-radius: 16px;
    background: color-mix(in srgb, var(--nest) 7%, transparent); }
  .how li { display: flex; gap: 12px; align-items: flex-start; padding: 14px 16px; }
  .how li + li { border-inline-start: 1px solid color-mix(in srgb, var(--nest) 24%, var(--stroke)); }
  .how b { display: block; font-size: 14.5px; font-weight: 680; }
  .how p { margin: 3px 0 0; font-size: 13px; line-height: 1.45; color: var(--ink); opacity: .82; }

  .body { display: grid; grid-template-columns: minmax(0, 1.55fr) minmax(300px, 1fr); gap: 16px; align-items: start; }
  .main, .side { display: grid; gap: 16px; min-width: 0; }

  .panel { display: grid; gap: 14px; padding: 18px; border-radius: 16px; min-width: 0;
    border: 1px solid color-mix(in srgb, var(--nest) 30%, var(--stroke)); background: color-mix(in srgb, var(--nest) 6%, transparent); }
  .panel.plain { border-color: var(--stroke); background: none; gap: 10px; }
  .panel.plain h3 { display: flex; align-items: center; gap: 8px; }
  .panel.plain h3 :global(svg) { color: var(--nest); flex: none; }
  .panel.plain p { margin: 0; font-size: 13.5px; line-height: 1.5; color: var(--ink); opacity: .86; }
  .step-head { display: flex; align-items: flex-start; gap: 12px; }
  h3 { margin: 0; font-size: 16px; line-height: 1.25; font-weight: 700; letter-spacing: -.012em; }
  .step-head p { margin: 3px 0 0; font-size: 13.5px; line-height: 1.4; color: var(--ink); opacity: .8; }

  /* Step 1: who can be a parent */
  .roster { display: grid; grid-template-columns: repeat(auto-fill, minmax(132px, 1fr)); gap: 10px; }
  .unit { position: relative; display: flex; flex-direction: column; align-items: center; gap: 3px; padding: 14px 8px 12px; min-height: 44px;
    border-radius: 14px; border: 1.5px solid color-mix(in srgb, var(--ink) 22%, transparent); background: none; color: var(--ink); font: inherit; cursor: pointer; text-align: center;
    transition: border-color .15s, background .15s, transform .12s; }
  .unit:hover:not(.off) { border-color: var(--nest); transform: translateY(-1px); }
  .unit:focus-visible { outline: 3px solid var(--nest); outline-offset: 2px; }
  .unit.on { border-color: var(--nest); background: color-mix(in srgb, var(--nest) 18%, transparent); }
  .unit.off { cursor: default; border-style: dashed; border-color: color-mix(in srgb, var(--ink) 16%, transparent); }
  .unit.off :global(.pet) { opacity: .5; filter: saturate(.6); }
  .unit b { font-size: 14px; font-weight: 680; overflow-wrap: anywhere; }
  .lvl { font-size: 12.5px; color: var(--dim); }
  .nth { font-size: 12px; color: var(--dim); }
  .state { display: inline-flex; align-items: center; justify-content: center; gap: 4px; margin-top: 4px; font-size: 12.5px; font-weight: 640; line-height: 1.3; }
  .state i { font-style: normal; opacity: .6; }
  .state.good { color: color-mix(in srgb, var(--good) 72%, var(--ink)); }
  .state.wait { color: color-mix(in srgb, var(--warn) 78%, var(--ink)); font-weight: 600; }
  .badge { position: absolute; top: 7px; left: 7px; display: inline-flex; align-items: center; gap: 3px; padding: 2px 8px 2px 6px; border-radius: 999px;
    font-size: 11.5px; font-weight: 720; background: var(--nest); color: var(--nest-ink); }
  .fine { display: flex; gap: 8px; align-items: flex-start; margin: 0; font-size: 13px; line-height: 1.45; color: var(--ink); opacity: .78; }
  .fine :global(svg) { flex: none; margin-top: 2px; }
  .lonely { display: flex; flex-direction: column; align-items: center; text-align: center; gap: 6px; padding: 14px 0 6px; }
  .lonely b { font-size: 15px; }
  .lonely p { margin: 0; font-size: 13.5px; line-height: 1.5; max-width: 46ch; opacity: .82; }

  /* Step 2: the pair, the bill, the button */
  .pairing { display: flex; align-items: center; justify-content: center; gap: 10px; flex-wrap: wrap; }
  .slot { width: 124px; min-height: 128px; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 6px; padding: 10px 6px;
    border-radius: 14px; border: 1.5px dashed color-mix(in srgb, var(--nest) 50%, var(--stroke)); }
  .slot.filled { border-style: solid; border-color: color-mix(in srgb, var(--nest) 55%, var(--stroke)); background: color-mix(in srgb, var(--nest) 10%, transparent); }
  .slot.egg { border-color: var(--stroke); background: none; }
  .slot b { font-size: 13.5px; font-weight: 680; text-align: center; overflow-wrap: anywhere; }
  .slot .hint { font-weight: 560; opacity: .75; }
  .ghost { width: 46px; height: 46px; border-radius: 50%; display: grid; place-items: center; font-size: 19px; font-weight: 760;
    color: color-mix(in srgb, var(--nest) 80%, var(--ink)); border: 1.5px dashed color-mix(in srgb, var(--nest) 55%, var(--stroke)); }
  .glyph { flex: none; color: color-mix(in srgb, var(--nest) 75%, var(--ink)); display: grid; place-items: center; }
  .receipt { margin: 0; display: grid; border-top: 1px solid color-mix(in srgb, var(--nest) 24%, var(--stroke)); }
  .receipt > div { display: flex; align-items: baseline; justify-content: space-between; gap: 16px; padding: 10px 2px;
    border-bottom: 1px solid color-mix(in srgb, var(--nest) 24%, var(--stroke)); }
  .receipt dt { font-size: 13.5px; color: var(--ink); opacity: .78; white-space: nowrap; }
  .receipt dd { margin: 0; display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 5px; text-align: end;
    font-size: 14.5px; font-weight: 680; font-variant-numeric: tabular-nums; }
  .receipt dd small { flex-basis: 100%; font-size: 12.5px; font-weight: 500; color: var(--dim); }
  .receipt dd.bad { color: color-mix(in srgb, var(--warn) 80%, var(--ink)); }
  .go { display: flex; align-items: center; gap: 14px; flex-wrap: wrap; }
  .why { font-size: 13.5px; line-height: 1.4; font-weight: 560; color: color-mix(in srgb, var(--warn) 80%, var(--ink)); flex: 1; min-width: 200px; }

  .btn { display: inline-flex; align-items: center; justify-content: center; gap: 7px; min-height: 38px; padding: 8px 16px; border-radius: 11px;
    border: 1.5px solid color-mix(in srgb, var(--nest) 50%, var(--stroke)); background: none; color: var(--ink); font: inherit; font-size: 14px; font-weight: 660; cursor: pointer; white-space: nowrap; }
  .btn:hover:enabled { background: color-mix(in srgb, var(--nest) 14%, transparent); }
  .btn.primary { min-height: 44px; padding: 10px 22px; font-size: 15px; font-weight: 720; background: var(--nest); border-color: var(--nest); color: var(--nest-ink); }
  .btn.primary:hover:enabled { background: #ffa5c0; }
  .btn.small { min-height: 36px; padding: 6px 14px; font-size: 13.5px; }
  .btn:disabled { opacity: .45; cursor: default; }
  .btn:focus-visible { outline: 3px solid var(--ink); outline-offset: 2px; }

  /* What happened, next to what caused it */
  .result { display: flex; align-items: flex-start; gap: 9px; margin: 0; padding: 11px 14px; border-radius: 12px; font-size: 14px; line-height: 1.4; font-weight: 600;
    border: 1.5px solid color-mix(in srgb, var(--warn) 60%, var(--stroke)); background: color-mix(in srgb, var(--warn) 13%, transparent); color: var(--ink); }
  .result :global(svg) { flex: none; margin-top: 1px; color: var(--warn); }
  .result.ok { border-color: color-mix(in srgb, var(--good) 60%, var(--stroke)); background: color-mix(in srgb, var(--good) 13%, transparent); }
  .result.ok :global(svg) { color: var(--good); }
  .empty { display: grid; place-content: center; justify-items: center; gap: 12px; padding: 48px 0; font-size: 14px; color: var(--dim); }

  /* Step 3 and the side notes */
  .eggs, .asks { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .eggs li, .asks li { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 12px; border: 1px solid color-mix(in srgb, var(--ink) 16%, transparent); }
  .eggs li.done { border-color: color-mix(in srgb, var(--good) 60%, var(--stroke)); background: color-mix(in srgb, var(--good) 10%, transparent); }
  .asks li { flex-direction: column; align-items: stretch; gap: 10px; }
  .grow { flex: 1; min-width: 0; display: grid; gap: 3px; }
  .grow b { font-size: 14px; font-weight: 680; line-height: 1.3; }
  .grow small { font-size: 12.5px; color: var(--dim); line-height: 1.35; }
  .bar { display: block; height: 6px; margin-top: 4px; border-radius: 9px; background: color-mix(in srgb, var(--ink) 12%, transparent); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 9px; background: var(--nest); }
  .none { margin: 0; font-size: 13.5px; line-height: 1.5; color: var(--ink); opacity: .78; }
  .pair-btns { display: inline-flex; gap: 8px; flex-wrap: wrap; }
  .privacy { display: grid; gap: 7px; padding-top: 10px; border-top: 1px solid var(--stroke); }
  .privacy > span { font-size: 13px; font-weight: 640; }
  .seg { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0; border: 1.5px solid var(--stroke); border-radius: 11px; overflow: hidden; }
  .seg button { min-height: 36px; padding: 6px 8px; border: 0; background: none; color: var(--ink); font: inherit; font-size: 13px; font-weight: 600; cursor: pointer; opacity: .8; }
  .seg button + button { border-inline-start: 1.5px solid var(--stroke); }
  .seg button.on { background: var(--nest); color: var(--nest-ink); opacity: 1; font-weight: 720; }
  .seg button:disabled { cursor: default; }

  @container nest (max-width: 900px) {
    .body { grid-template-columns: minmax(0, 1fr); }
  }
  @container nest (max-width: 640px) {
    .how li { flex-direction: column; align-items: center; text-align: center; gap: 6px; padding: 12px 6px; }
    .how b { font-size: 13px; line-height: 1.25; }
    .how p { display: none; }
    .roster { grid-template-columns: repeat(auto-fill, minmax(118px, 1fr)); }
    .slot { width: 96px; min-height: 112px; }
    .slot.egg, .glyph:last-of-type { display: none; }
  }

  /* ---- On a phone: the whole screen, one column, as the adventure ---- */
  .touch { position: fixed; inset: 0; z-index: 4; margin: 0; }
  .touch .veil { background: color-mix(in srgb, var(--background) 88%, transparent); }
  .touch .sheet { --gutter: 16px; height: 100%; }
  .navbar { position: sticky; top: 0; z-index: 2; display: flex; align-items: center; gap: 2px; min-height: calc(var(--safe-top, 0px) + 52px);
    padding: var(--safe-top, 0px) var(--gutter) 0 4px; border-bottom: 1px solid var(--stroke);
    background: color-mix(in srgb, var(--background) 92%, transparent); -webkit-backdrop-filter: blur(20px) saturate(1.3); backdrop-filter: blur(20px) saturate(1.3); }
  .navbar h2 { flex: 1; min-width: 0; padding: 9px 0; font-size: 17px; line-height: 1.25; font-weight: 640; letter-spacing: -.024em; }
  .leave { flex: none; color: var(--ink); }
  .touch .scroll { padding: 14px var(--gutter) calc(var(--safe-bottom, 0px) + 28px); overscroll-behavior: contain; }
  .touch .panel { padding: 16px 14px; }
  .touch .unit { min-height: 52px; }
  .touch .go { flex-direction: column; align-items: stretch; }
  .touch .go .btn { width: 100%; min-height: 48px; }
  .touch .why { min-width: 0; }
  .touch .btn.small { min-height: 44px; }
  .touch .seg button { min-height: 44px; }
</style>
