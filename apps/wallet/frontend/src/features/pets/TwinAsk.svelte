<script lang="ts">
  // Asking another player for a twin nest, inside the Nesting page's twin-eggs panel: pick one of your
  // Oriens, find the player by name, pick one of theirs, send. Nothing is paid until they accept. Below it,
  // the requests you sent that are still waiting, each of which you can take back.
  import Check from '@lucide/svelte/icons/check';
  import Info from '@lucide/svelte/icons/info';
  import Search from '@lucide/svelte/icons/search';
  import Send from '@lucide/svelte/icons/send';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import Orien from './Orien.svelte';
  import { level, type Evo, type Stage } from './orien.ts';
  import type { Outfit } from './outfits.ts';
  import { display } from '../../preferences.svelte.ts';
  import Ray from '../../components/Ray.svelte';
  import { marketError, marketMessage } from './copy.ts';
  import { market } from '../orienverse/market.ts';
  import { haptic, keepInView } from '../../platform.ts';

  /** What the Market says about one of your Oriens as a parent. */
  type Fact = { id: number; ready: boolean; why: string | null; cost: number | null; twin_left?: number };
  type Ask = {
    id: number; direction: 'sent' | 'received'; from_orien: number; to_orien: number; expires: number;
    to_name?: string | null; to_orien_name?: string | null;
  };
  type NestFacts = {
    requests: Ask[]; parents?: Fact[]; pay_blocked?: string | null;
    /** Requests you may still send today. A Market from before asking was built sends none: then there is no asking. */
    requests_left?: number; daily_requests?: number; weekly_twin_nests?: number;
  };
  type Mine = { id: number; name: string | null; seed: number; stage: Stage; evo?: Evo; outfit?: Outfit | null };
  type Theirs = {
    id: number; name: string | null; seed: number; stage: string; evo?: Evo; outfit?: Outfit | null; fed_days?: number;
    ready: boolean; block: 'young' | 'hungry' | 'spent' | 'resting' | 'week' | null; why: string | null; family: boolean; asked: boolean;
  };
  /** POST /pets/nest/partner: a player, whether you may ask them, and their Oriens. */
  type Partner = {
    owner: { id: number; name: string };
    allowed: boolean; reason: 'self' | 'nobody' | 'following' | 'no_oriens' | null;
    oriens: Theirs[]; requests_left: number;
  };

  let { info, oriens, rays = null, free = false, freeSpots = null, clock, touch = false, reload }: {
    info: NestFacts;
    /** Your Oriens, as the page draws them. */
    oriens: Mine[];
    /** Whole Rays you can spend now, when known. */
    rays?: number | null;
    /** Nesting costs this account nothing. */
    free?: boolean;
    freeSpots?: number | null;
    /** The page's clock, in seconds, for the time each request has left. */
    clock: number;
    touch?: boolean;
    /** Reads the page again after something changed. */
    reload: () => Promise<void> | void;
  } = $props();

  const { t, tr, format } = display();
  const door = market();
  const said = (text: string) => marketMessage(text, t, format);
  const fault = (e: unknown) => marketError(e, t, format);
  const nameOf = (o: { name: string | null } | null | undefined) => o?.name ?? t('Orien');

  const MIN_FED_DAYS = 7;
  const MAX_NESTS = 5;

  let open = $state(false);
  let mine = $state(0);
  let wanted = $state('');
  let found = $state<Partner | null>(null);
  let theirs = $state(0);
  let seeking = $state(false);
  let findId = 0;
  let busy = $state(false);
  /** What went wrong finding the player. */
  let issue = $state('');
  let notice = $state('');
  let ok = $state(false);

  const can = $derived(info.requests_left != null);
  const daily = $derived(info.daily_requests ?? 10);
  const weekly = $derived(info.weekly_twin_nests ?? 2);
  const left = $derived(found?.requests_left ?? info.requests_left ?? 0);
  const facts = $derived(new Map((info.parents ?? []).map(p => [p.id, p])));
  /** Each of your Oriens for a nest with someone else: ready, or the one thing in its way. */
  const own = $derived(oriens.map(o => {
    const f = facts.get(o.id);
    if (!f) return { o, ready: false, why: '', cost: null as number | null };
    if (!f.ready) return { o, ready: false, why: f.why ? said(f.why) : '', cost: f.cost };
    if (f.twin_left === 0) return { o, ready: false, why: format('Has had its {0} twin nests this week', weekly), cost: f.cost };
    return { o, ready: true, why: '', cost: f.cost };
  }));
  const picked = $derived(own.find(x => x.o.id === mine) ?? null);
  const partner = $derived(found?.allowed ? found.oriens.find(x => x.id === theirs) ?? null : null);
  const sent = $derived(info.requests.filter(r => r.direction === 'sent'));

  /** Why asking can't start at all. Empty when it can. */
  const shut = $derived.by(() => {
    if (!own.some(x => x.ready)) return t('None of your Oriens can nest with another player right now.');
    if (freeSpots === 0) return t('No free spot in your houses. Get another house first (Your Houses, in the village).');
    if (left <= 0) return format('You’ve sent all {0} requests for today.', daily);
    return '';
  });
  /** Why they may not be asked, when the Market says so. */
  const closed = $derived.by(() => {
    if (!found) return '';
    const who = found.owner.name;
    switch (found.reason) {
      case 'self': return t('That’s you. To pair two of your own Oriens, use steps 1 and 2 of this page.');
      case 'nobody': return format('{0} isn’t taking nest requests.', who);
      case 'following': return format('{0} only takes nest requests from people they follow.', who);
      case 'no_oriens': return format('{0} has no named Oriens yet.', who);
      default: return '';
    }
  });
  /** Why one of their Oriens can't be picked, in the order someone would fix it. */
  function inTheWay(x: Theirs) {
    if (x.asked) return t('Already asked');
    if (x.family) return format('Same family as {0}', nameOf(picked?.o));
    switch (x.block) {
      case 'young': return format('Needs {0} fed days ({1} so far)', MIN_FED_DAYS, x.fed_days ?? 0);
      case 'hungry': return t('Not fed today');
      case 'spent': return format('Has nested {0} times, the most allowed', MAX_NESTS);
      case 'resting': return t('Resting until it has had 3 days off');
      case 'week': return format('Has had its {0} twin nests this week', weekly);
      default: return x.ready ? '' : x.why ? said(x.why) : t('Can’t nest right now');
    }
  }
  /** Why Send is off. Empty when it can go. */
  const blocked = $derived.by(() => {
    if (!picked) return t('Pick one of your Oriens.');
    if (!found) return t('Find the other player.');
    // Why is already said under the name; here, what to do about it.
    if (!found.allowed || found.reason) return t('Find a different player to ask.');
    if (!partner) return t('Pick one of their Oriens.');
    if (left <= 0) return format('You’ve sent all {0} requests for today.', daily);
    if (!free && info.pay_blocked) return format('You can’t pay with Rays yet: {0}.', tr(info.pay_blocked));
    if (!free && picked.cost != null && rays != null && rays < picked.cost) return format('You need {0} Rays and have {1}.', picked.cost, rays);
    return '';
  });

  const span = (secs: number) => {
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    return h > 0 ? format('{0}h {1}m', h, m) : format('{0}m', Math.max(1, m));
  };

  /** What one request you sent is waiting on, as one line. */
  const waiting = (r: Ask) => [
    r.to_orien_name ? format('Their Orien: {0}', r.to_orien_name) : '',
    format('Waiting for their answer · {0} left', span(Math.max(60, r.expires - clock))),
  ].filter(Boolean).join(' · ');

  function say(good: boolean, text: string) { ok = good; notice = text; }

  function start() {
    if (shut) return;
    open = true; notice = '';
    const ready = own.filter(x => x.ready);
    if (ready.length === 1) mine = ready[0]!.o.id;
  }

  function stop() {
    findId++;
    seeking = false;
    open = false; mine = 0; wanted = ''; found = null; theirs = 0; issue = '';
  }
  /** The phone's back gesture: closes the asking, not the whole page. False when it isn't open. */
  export function back() {
    if (!open) return false;
    stop();
    return true;
  }

  /** Looks the player up. Their Oriens come back marked for the Orien you picked, so it is asked again when that changes. */
  async function find(quiet = false) {
    const who = (quiet ? found?.owner.name ?? '' : wanted).trim().replace(/^@/, '');
    if (!who) return;
    const id = ++findId;
    seeking = true; issue = '';
    if (!quiet) { found = null; theirs = 0; }
    try {
      const answer = await door('POST', '/pets/nest/partner', { name: who, from_orien: mine || null }) as Partner;
      if (id !== findId) return;
      found = answer;
      if (!answer.oriens.some(x => x.id === theirs && x.ready && !x.family && !x.asked)) theirs = 0;
    } catch (e) {
      if (id !== findId) return;
      if (quiet && found) {
        found = { ...found, oriens: found.oriens.map(x => ({ ...x, family: false, asked: false })) };
        theirs = 0;
      }
      issue = fault(e);
    } finally { if (id === findId) seeking = false; }
  }

  function pickMine(id: number) {
    if (busy || mine === id) return;
    mine = id;
    haptic('select');
    if (found) void find(true);
  }

  async function send() {
    if (busy || blocked || !found || !partner || !picked) return;
    busy = true; notice = '';
    const who = found.owner.name;
    try {
      await door('POST', '/pets/nest/request', { from_orien: picked.o.id, to_owner: found.owner.id, to_orien: partner.id });
      stop();
      await reload();
      say(true, format('Request sent. {0} has 24 hours to answer.', who));
      haptic('success');
    } catch (e) {
      say(false, fault(e));
      haptic('error');
    } finally { busy = false; }
  }

  async function takeBack(id: number) {
    if (busy) return;
    busy = true; notice = '';
    try {
      await door('POST', `/pets/nest/requests/${id}/cancel`, {});
      await reload();
      say(true, t('Request taken back.'));
    } catch (e) {
      say(false, fault(e));
    } finally { busy = false; }
  }

  /** Escape closes the asking, not the whole page. */
  function keys(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !open) return;
    e.stopPropagation();
    stop();
  }
</script>

{#if can}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="ask" class:touch onkeydown={keys}>
    {#if !open}
      <div class="opener">
        <button class="btn" disabled={!!shut || busy} onclick={start}><UserPlus size={16}/>{t('Ask another player')}</button>
        {#if shut}
          <span class="why">{shut}</span>
        {:else}
          <span class="quota">{format('{0} of {1} requests left today', left, daily)}</span>
        {/if}
      </div>
    {:else}
      <div class="flow" role="group" aria-label={t('Ask another player')}>
        <div class="flow-head">
          <b>{t('Ask another player')}</b>
          <button class="btn small" disabled={busy} onclick={stop}>{t('Cancel')}</button>
        </div>
        <p class="intro">{t('Nothing is paid until they accept. Then each of you pays for your own Orien, and you each get an egg.')}</p>

        <div class="step">
          <span class="num">1</span>
          <div class="part">
            <b class="q">{t('Pick your Orien')}</b>
            <div class="rows">
              {#each own as x (x.o.id)}
                {@const on = x.o.id === mine}
                <button type="button" class="row" class:on class:off={!x.ready} aria-pressed={on} aria-disabled={!x.ready}
                  onclick={() => { if (x.ready) pickMine(x.o.id); }}>
                  <Orien seed={x.o.seed} stage={x.o.stage} evo={x.o.evo ?? 0} outfit={x.o.outfit} size={40} portrait/>
                  <span class="who"><b>{nameOf(x.o)}</b><small>{t(level(x.o.stage))}</small></span>
                  {#if x.ready}
                    <span class="state good">{#if on}<Check size={14}/>{/if}{t('Ready')}{#if x.cost != null && !free}<i>·</i><Ray size={12}/>{x.cost}{/if}</span>
                  {:else}
                    <span class="state wait">{x.why}</span>
                  {/if}
                </button>
              {/each}
            </div>
          </div>
        </div>

        <div class="step">
          <span class="num">2</span>
          <div class="part">
            <label class="q" for="twin-who">{t('Find the other player')}</label>
            <form class="seek" onsubmit={e => { e.preventDefault(); void find(); }}>
              <input id="twin-who" use:keepInView bind:value={wanted} maxlength="21" autocomplete="off" autocapitalize="off" spellcheck="false"
                placeholder={t('Their username')} disabled={busy}/>
              <button class="btn" disabled={seeking || busy || wanted.trim().replace(/^@/, '').length < 3}>
                <Search size={15}/>{seeking ? t('Looking…') : t('Find')}
              </button>
            </form>
            {#if issue}
              <p class="result" role="status"><Info size={16}/><span>{issue}</span></p>
            {:else if found && closed}
              <p class="result" role="status"><Info size={16}/><span>{closed}</span></p>
            {/if}
          </div>
        </div>

        {#if found?.allowed && found.oriens.length}
          <div class="step">
            <span class="num">3</span>
            <div class="part">
              <b class="q">{format('Pick one of {0}’s Oriens', found.owner.name)}</b>
              <div class="rows">
                {#each found.oriens as x (x.id)}
                  {@const bar = inTheWay(x)}
                  {@const on = x.id === theirs}
                  <button type="button" class="row" class:on class:off={!!bar} aria-pressed={on} aria-disabled={!!bar}
                    onclick={() => { if (!bar && !busy) theirs = x.id; }}>
                    <Orien seed={x.seed} stage={level(x.stage)} evo={x.evo ?? 0} outfit={x.outfit} size={40} portrait/>
                    <span class="who"><b>{nameOf(x)}</b><small>{t(level(x.stage))}</small></span>
                    {#if bar}
                      <span class="state wait">{bar}</span>
                    {:else}
                      <span class="state good">{#if on}<Check size={14}/>{/if}{t('Ready')}</span>
                    {/if}
                  </button>
                {/each}
              </div>
            </div>
          </div>
        {/if}

        {#if picked && partner && found}
          <p class="sum">
            {#if free}
              {format('When {0} accepts, you each get an egg that hatches a day later. It costs you nothing.', found.owner.name)}
            {:else if picked.cost != null}
              {format('When {0} accepts, you pay {1} Rays for {2} and they pay for {3}. You each get an egg that hatches a day later.',
                found.owner.name, picked.cost, nameOf(picked.o), nameOf(partner))}
            {:else}
              {format('When {0} accepts, you each pay for your own Orien and you each get an egg that hatches a day later.', found.owner.name)}
            {/if}
          </p>
        {/if}
        <div class="go">
          <button class="btn primary" disabled={busy || !!blocked} onclick={send}><Send size={15}/>{busy ? t('Sending…') : t('Send request')}</button>
          {#if blocked}<span class="why">{blocked}</span>{/if}
        </div>
        {#if notice}
          <p class="result" class:ok role="status">{#if ok}<Check size={16}/>{:else}<Info size={16}/>{/if}<span>{notice}</span></p>
        {/if}
        <p class="fine">{format('{0} of {1} requests left today. A request waits 24 hours for an answer, and an Orien can have {2} twin nests a week.', left, daily, weekly)}</p>
      </div>
    {/if}

    {#if notice && !open}
      <p class="result" class:ok role="status">{#if ok}<Check size={16}/>{:else}<Info size={16}/>{/if}<span>{notice}</span></p>
    {/if}

    {#if sent.length}
      <ul class="sent" aria-label={t('Requests you sent')}>
        {#each sent as r (r.id)}
          <li>
            <span class="grow">
              <b>{format('You asked {0} to nest with {1}', r.to_name ?? t('a player'), nameOf(oriens.find(o => o.id === r.from_orien)))}</b>
              <small>{waiting(r)}</small>
            </span>
            <button class="btn small" disabled={busy} onclick={() => takeBack(r.id)}>{t('Take back')}</button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{/if}

<style>
  /* Lives in the Nesting page's twin-eggs panel and takes its colours (--nest, --good, --warn) from it. */
  .ask { display: grid; gap: 10px; min-width: 0; }
  .opener { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .quota { font-size: 13px; color: var(--ink); opacity: .78; }
  .why { flex: 1; min-width: 120px; font-size: 13.5px; line-height: 1.4; font-weight: 560; color: color-mix(in srgb, var(--warn, #ffb35c) 80%, var(--ink)); }

  .flow { display: grid; gap: 14px; padding: 14px; border-radius: 14px; min-width: 0;
    border: 1px solid color-mix(in srgb, var(--nest, #ff8fb0) 38%, transparent); background: color-mix(in srgb, var(--nest, #ff8fb0) 7%, transparent); }
  .flow-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  .flow-head b { font-size: 15px; font-weight: 700; }
  .intro { margin: -6px 0 0; font-size: 13.5px; line-height: 1.45; color: var(--ink); opacity: .86; }
  .step { display: flex; align-items: flex-start; gap: 10px; min-width: 0; }
  .num { flex: none; width: 24px; height: 24px; border-radius: 50%; display: grid; place-items: center; font-size: 13px; font-weight: 760;
    background: var(--nest, #ff8fb0); color: var(--nest-ink, #4a2030); }
  .part { flex: 1; min-width: 0; display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; }
  .q { font-size: 14px; font-weight: 680; line-height: 24px; }

  .rows { display: grid; gap: 6px; }
  .row { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 52px; padding: 6px 10px; border-radius: 12px; text-align: start;
    border: 1.5px solid color-mix(in srgb, var(--ink) 22%, transparent); background: none; color: var(--ink); font: inherit; cursor: pointer;
    transition: border-color .15s, background .15s; }
  .row:hover:not(.off) { border-color: var(--nest, #ff8fb0); }
  .row:focus-visible { outline: 3px solid var(--nest, #ff8fb0); outline-offset: 2px; }
  .row.on { border-color: var(--nest, #ff8fb0); background: color-mix(in srgb, var(--nest, #ff8fb0) 18%, transparent); }
  .row.off { cursor: default; border-style: dashed; border-color: color-mix(in srgb, var(--ink) 16%, transparent); }
  .row.off :global(.pet) { opacity: .5; filter: saturate(.6); }
  .who { flex: 1; min-width: 0; display: grid; gap: 1px; }
  .who b { font-size: 14px; font-weight: 680; overflow-wrap: anywhere; }
  .who small { font-size: 12.5px; color: var(--dim); }
  .state { flex: none; max-width: 52%; display: inline-flex; align-items: center; justify-content: flex-end; gap: 4px; font-size: 12.5px; font-weight: 640;
    line-height: 1.3; text-align: end; }
  .state i { font-style: normal; opacity: .6; }
  .state.good { color: color-mix(in srgb, var(--good, #4fd8b8) 72%, var(--ink)); }
  .state.wait { color: color-mix(in srgb, var(--warn, #ffb35c) 78%, var(--ink)); font-weight: 600; text-wrap: balance; }

  .seek { display: flex; gap: 8px; min-width: 0; }
  .seek input { flex: 1; width: 100%; min-width: 0; min-height: 40px; padding: 8px 12px; border-radius: 11px; font: inherit; font-size: 14.5px; color: var(--ink);
    border: 1.5px solid color-mix(in srgb, var(--ink) 26%, transparent); background: color-mix(in srgb, var(--background) 55%, transparent); }
  .seek input::placeholder { color: var(--dim); }
  .seek input:focus-visible { outline: 3px solid var(--nest, #ff8fb0); outline-offset: 1px; border-color: var(--nest, #ff8fb0); }

  .sum { margin: 0; padding: 10px 12px; border-radius: 12px; font-size: 13.5px; line-height: 1.45; font-weight: 560;
    border: 1px solid color-mix(in srgb, var(--nest, #ff8fb0) 34%, transparent); }
  .go { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .fine { margin: 0; font-size: 12.5px; line-height: 1.45; color: var(--ink); opacity: .74; }

  .btn { display: inline-flex; align-items: center; justify-content: center; gap: 7px; min-height: 38px; padding: 8px 16px; border-radius: 11px;
    border: 1.5px solid color-mix(in srgb, var(--nest, #ff8fb0) 55%, var(--stroke)); background: none; color: var(--ink); font: inherit; font-size: 14px;
    font-weight: 640; cursor: pointer; white-space: nowrap; }
  .btn:hover:enabled { background: color-mix(in srgb, var(--nest, #ff8fb0) 14%, transparent); }
  /* The phone app's page has a .primary of its own (full width, 48px tall, a shadow, a top margin after .done): not here. */
  .btn.primary { width: auto; height: auto; margin: 0; box-shadow: none; min-height: 44px; padding: 10px 22px; font-size: 15px; font-weight: 720; background: var(--nest, #ff8fb0); border-color: var(--nest, #ff8fb0);
    color: var(--nest-ink, #4a2030); }
  .btn.primary:hover:enabled { background: #ffa5c0; }
  .btn.small { min-height: 36px; padding: 6px 14px; font-size: 13.5px; }
  .btn:disabled { opacity: .45; cursor: default; }
  .btn:focus-visible { outline: 3px solid var(--ink); outline-offset: 2px; }

  .result { display: flex; align-items: flex-start; gap: 9px; margin: 0; padding: 10px 12px; border-radius: 12px; font-size: 13.5px; line-height: 1.4; font-weight: 600;
    border: 1px solid color-mix(in srgb, var(--warn, #ffb35c) 55%, var(--stroke)); background: color-mix(in srgb, var(--warn, #ffb35c) 12%, transparent); }
  .result :global(svg) { flex: none; margin-top: 1px; color: var(--warn, #ffb35c); }
  .result.ok { border-color: color-mix(in srgb, var(--good, #4fd8b8) 60%, var(--stroke)); background: color-mix(in srgb, var(--good, #4fd8b8) 13%, transparent); }
  .result.ok :global(svg) { color: var(--good, #4fd8b8); }

  .sent { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .sent li { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 12px; border: 1px solid color-mix(in srgb, var(--ink) 16%, transparent); }
  .grow { flex: 1; min-width: 0; display: grid; gap: 3px; }
  .grow b { font-size: 14px; font-weight: 680; line-height: 1.3; overflow-wrap: anywhere; }
  .grow small { font-size: 12.5px; color: var(--dim); line-height: 1.35; }

  /* A phone: thumb-sized targets, the buttons full width under what they belong to. */
  .touch .flow { padding: 12px; }
  .touch .row { min-height: 56px; }
  .touch .btn { min-height: 44px; }
  .touch .btn.primary { min-height: 48px; }
  .touch .who small, .touch .state, .touch .fine, .touch .grow small { font-size: 13px; }
  .touch .seek input { min-height: 46px; font-size: 16px; }
  .touch .opener, .touch .go { flex-direction: column; align-items: stretch; }
  .touch .why { min-width: 0; }
  .touch .sent li { flex-direction: column; align-items: stretch; gap: 10px; }
</style>
