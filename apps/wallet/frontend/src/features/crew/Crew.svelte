<script lang="ts">
  import { onDestroy, onMount, tick, untrack, type Snippet } from 'svelte';
  import Toast from '../../components/Toast.svelte';
  import Flag from '@lucide/svelte/icons/flag';
  import Search from '@lucide/svelte/icons/search';
  import Trophy from '@lucide/svelte/icons/trophy';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import Users from '@lucide/svelte/icons/users-round';
  import Pickaxe from '@lucide/svelte/icons/pickaxe';
  import Clock from '@lucide/svelte/icons/clock';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import Check from '@lucide/svelte/icons/check';
  import Globe from '@lucide/svelte/icons/globe';
  import Lock from '@lucide/svelte/icons/lock';
  import Network from '@lucide/svelte/icons/network';
  import TrendingUp from '@lucide/svelte/icons/trending-up';
  import Sliders from '@lucide/svelte/icons/sliders-horizontal';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import X from '@lucide/svelte/icons/x';
  import Ray from '../../components/Ray.svelte';
  import Loading from '../../components/Loading.svelte';
  import Modal from '../../components/Modal.svelte';
  import Avatar from '../messages/Avatar.svelte';
  import StakeChecks from './StakeChecks.svelte';
  import Emblem from './Emblem.svelte';
  import Invite from './Invite.svelte';
  import { crewColours, goalText, popularGlyphs, inviteCode, until, shareLimit, validatorLabel } from './crew.ts';
  import { glyphNames } from './glyphs.ts';
  import { glyphLabel, glyphMatches } from './glyph-text.ts';
  import type { Label } from '../../labels.ts';
  import type { LastShown } from '../../services/lastShown.ts';
  import { display } from '../../preferences.svelte.ts';
  import { problem as problemText, type CommunityClient, type CrewList, type CrewPage, type CrewSummary } from '../../services/community.ts';

  let { menu, banner, client, viewer, signIn, last }: {
    /** What this page showed last, for its next visit. */
    last?: LastShown;
    menu: Snippet; banner?: Snippet<[boolean?, boolean?]>; client: CommunityClient; viewer?: number | null;
    signIn?: () => void;
  } = $props();
  const { t, format, tr, settings } = display();
  const icons = { recruit: UserPlus, together: Pickaxe, clock: Clock, full_house: Users, stake_hold: Lock, stake_spread: Network, stake_more: TrendingUp };
  // Staking goals are settled once the week is over.
  const staking = (goal: string) => goal === 'stake_hold' || goal === 'stake_spread';
  const validators = (n: number) => n === 1 ? t('1 validator') : format('{0} validators', n);
  const whose = untrack(() => last?.now());
  const kept = untrack(() => last?.get('crew'));
  let page = $state.raw<CrewPage | null>(kept?.page ?? null);
  let list = $state.raw<CrewList | null>(kept?.list ?? null);
  // The whole list, kept while a search shows part of it.
  let everyone = $state.raw<CrewList | null>(kept?.list ?? null);
  $effect(() => { if (whose && (page || everyone)) last?.put('crew', { page, list: everyone }, whose); });
  let loading = $state(!kept?.page?.crew && !kept?.list);
  // Until this visit's own answer, what shows is the last visit's.
  let old = !!kept;
  /** Whole ORN, for the big figures: decimals don't fit there. */
  // The Market sends crew amounts already in ORN ("31000", "7.99"), not in base units.
  const whole = (value?: string | number) => Math.floor(Number(value || 0)).toLocaleString();
  const units = (value?: string | number) => Number(value || 0).toLocaleString(undefined, { maximumFractionDigits: 2 });
  let problem = $state('');
  let busy = $state(false);
  let term = $state('');
  let seatsOnly = $state(false);
  let inviting = $state(false);
  // The leaderboard of every crew, in place of the page.
  let boardView = $state(false);
  let participation = $state(false);
  const ranking = $derived(participation ? list?.participation : list?.board);
  const local = (seconds: number) => new Date(seconds * 1000).toLocaleString(settings.language, { weekday: 'short', hour: 'numeric', minute: '2-digit' });
  const slotNames = { covered: 'Covered', missed: 'Missed', unrecorded: 'No checkpoint', future: 'Upcoming' } as const;
  // The Market has no crews yet (an older server).
  let unavailable = $state(false);
  let editing = $state(false);
  let now = $state(Date.now() / 1000);
  // Starting a crew.
  let name = $state('');
  let emblem = $state('moon');
  const colourNames: Record<string, Label> = {
    violet: 'Violet', blue: 'Blue', teal: 'Teal', green: 'Green', amber: 'Amber', orange: 'Orange', rose: 'Rose', pearl: 'Pearl',
  };
  let colour = $state('violet');
  let glyphTerm = $state('');
  let open = $state(true);
  // Joining by a pasted link.
  let pasted = $state('');
  let pasteField = $state<HTMLElement>();
  let timer: ReturnType<typeof setInterval>;
  const days = $derived(new Intl.DateTimeFormat(settings.language, { day: 'numeric', month: 'short' }));
  const crew = $derived(page?.crew ?? null);
  const stakers = $derived((page?.members ?? []).filter(m => Number(m.staked) > 0).length);
  const shown = $derived((list?.crews ?? []).filter(c => !seatsOnly || !c.full));
  const topHours = $derived(Math.max(1, ...(page?.members ?? []).map(m => m.hours)));
  const code = $derived(inviteCode(pasted));

  async function load() {
    if (!viewer) { loading = false; await loadList(); old = false; return; }
    try { page = await client.request(viewer, { kind: 'crew' }); problem = ''; unavailable = false; }
    // Before the Market has crews, say so quietly instead of an error.
    catch (e) { if (page) problem = t(problemText(e)); else unavailable = true; }
    if (!page?.crew || boardView) await loadList();
    loading = old = false;
  }
  async function loadList() {
    const asked = term.trim();
    try {
      list = await client.request(viewer ?? null, { kind: 'crews', term: asked });
      if (!asked) everyone = list;
      unavailable = false;
    } catch (e) {
      unavailable = true;
      // The page says so itself only where it has no crews to show.
      if (old && list) problem = t(problemText(e));
    }
  }
  onMount(() => {
    void load();
    timer = setInterval(() => { now = Date.now() / 1000; if (!document.hidden && !busy) void load(); }, 60_000);
  });
  onDestroy(() => clearInterval(timer));
  export function home() { inviting = false; editing = false; boardView = false; void load(); }
  /** Open a crew link (orien.network/c/<slug>?i=<code>): an invite goes in
   *  the "Have an invite link?" field, ready to Join; a crew's own link
   *  searches the public crews for it. In a crew, its page stays. */
  export async function follow(link: { slug?: string; code?: string }) {
    inviting = false; editing = false; boardView = false;
    if (link.code) { pasted = link.code; term = ''; }
    else if (link.slug) term = link.slug.replace(/-/g, ' ').trim().slice(0, 40);
    await load();
    // A taken name gets "-2" and so on after its slug, which the name lacks.
    const bare = link.slug?.replace(/-\d+$/, '');
    if (!link.code && link.slug && bare && bare !== link.slug && !crew && !list?.crews.some(c => c.slug === link.slug)) {
      term = bare.replace(/-/g, ' ').trim().slice(0, 40);
      await loadList();
    }
    if (link.code && !crew) { await tick(); pasteField?.scrollIntoView({ block: 'center', behavior: 'smooth' }); }
  }
  export function leaderboard() { inviting = false; editing = false; boardView = true; void loadList(); }
  /** A back step inside Crew: from the leaderboard to the page it opened
   *  over. False when there is nothing to go back to here. */
  /** Whether Back stays on this page: from a crew's page to the list. */
  export function inside() { return !!boardView; }
  export function back() { if (!boardView) return false; home(); return true; }

  async function act(run: () => Promise<CrewPage>) {
    if (busy) return;
    busy = true; problem = '';
    try { page = await run(); if (!page.crew) await loadList(); }
    catch (e) { problem = t(problemText(e)); }
    finally { busy = false; }
  }
  const join = (c: CrewSummary) => act(() => client.request(viewer!, { kind: 'crew_join', crew: c.slug }));
  const joinLink = () => code && act(() => client.request(viewer!, { kind: 'crew_join', code }));
  function start(event: Event) {
    event.preventDefault();
    if (!name.trim()) return;
    void act(() => client.request(viewer!, { kind: 'crew_start', name: name.trim(), motto: '', emblem, colour, public: open }));
  }
  // Picking never moves anything: the pick is highlighted where it sits.
  // One found by search sits at the end of the list once the search clears.
  function glyphChoices(selected: string, term: string) {
    if (term.trim()) return glyphMatches(glyphNames, term, settings.language, 64);
    return popularGlyphs.includes(selected) ? popularGlyphs : [...popularGlyphs, selected];
  }
  function goalLine(g: NonNullable<CrewPage['goals']>[number]) {
    if (g.goal === 'together') return format('{0} of {1} h', g.done, g.target);
    if (g.goal === 'clock') return format('{0} of 24', g.done);
    return format('{0} of {1}', g.done, g.target);
  }
</script>

{#snippet boardLink()}
  <button class="ui-chip board-link" onclick={leaderboard}>
    <Trophy size={15}/>{t('Leaderboard')}
  </button>
{/snippet}

{#snippet emblemPicker(selected: string, tint: string | null | undefined, pick: (e: string) => void)}
  <label class="search glyphs"><Search size={15}/><input bind:value={glyphTerm} placeholder={t('Search glyphs')} aria-label={t('Search glyphs')}/></label>
  <div class="emblems" role="radiogroup" aria-label={t('Emblem')}>
    {#each glyphChoices(selected, glyphTerm) as e (e)}
      {@const label = glyphLabel(e, settings.language)}
      <button type="button" role="radio" aria-checked={selected === e} aria-label={label} title={label} class:on={selected === e} onclick={() => pick(e)}>
        <Emblem emblem={e} colour={tint} size={34}/>
      </button>
    {:else}
      <p class="note">{t('No glyph has that name.')}</p>
    {/each}
  </div>
{/snippet}

{#snippet colourPicker(glyph: string, selected: string | null | undefined, colours: string[], pick: (c: string) => void)}
  <div class="emblems colours" role="radiogroup" aria-label={t('Crew colour')}>
    {#each colours as c}
      {@const label = t(colourNames[c] ?? 'Crew colour')}
      <button type="button" role="radio" aria-checked={selected === c} aria-label={label} title={label} class:on={selected === c} onclick={() => pick(c)}>
        <Emblem emblem={glyph} colour={c} size={30}/>
      </button>
    {/each}
  </div>
{/snippet}

{#snippet reward(g: NonNullable<CrewPage['goals']>[number])}
  {#if g.met}
    <span class="paid"><Check size={14}/>{g.earned ? format('{0} Rays earned', g.earned) : t('Goal complete')}</span>
  {:else}
    <span class="reward"><Ray size={13}/>{format('{0} Rays', g.rays)}</span>
  {/if}
{/snippet}

<div class="crew">
  <header data-tauri-drag-region>
    {@render menu()}
    {#if boardView}
      <button class="icon board-back" aria-label={t('Back')} onclick={back}><ArrowLeft size={16}/></button>
    {/if}
    <h1><Flag size={16}/>{t('Crew')}</h1>
    <span class="sep">/</span>
    {#if boardView}
      <b>{t('Leaderboard')}</b>
    {:else if crew}
      <b class="name"><Emblem emblem={crew.emblem} colour={crew.colour} size={18}/>{crew.name}</b>
    {:else}
      <b>{t('Find a crew')}</b>
    {/if}
    <div class="drag" data-tauri-drag-region></div>
    {#if crew && page && !boardView}
      <button class="icon" title={t('Crew settings')} aria-label={t('Crew settings')} onclick={() => editing = true}><Sliders size={16}/></button>
      <button class="action primary" onclick={() => inviting = true}><UserPlus size={15}/>{t('Invite')}</button>
    {:else if !loading && !crew && !boardView}
      <small class="seats">{t('You’re not in a crew yet')}</small>
    {/if}
    {@render banner?.(false)}
  </header>

  {#if loading}
    <div class="center"><Loading/></div>
  {:else if boardView}
    <div class="body board">
      <section class="intro">
        <h2>{t('Crew leaderboard')}</h2>
        <div class="sorting">
          <button class="action" class:primary={!participation} aria-pressed={!participation} onclick={() => participation = false}>{t('Hours mined')}</button>
          <button class="action" class:primary={participation} aria-pressed={participation} onclick={() => participation = true}>{t('Participation')}</button>
        </div>
        <p>{participation ? t('Ranked by the share of members mining or staking this week. Crews need 3 members. Stake is provisional until reset.') : t('Every crew, public and private, ranked by hours mined this week. Resets Monday 00:00 UTC.')}</p>
      </section>
      {#if ranking?.length}
        <div class="row ranked labels"><span>#</span><span>{t('Crew')}</span><span>{t('Members')}</span><span>{t('Goals')}</span><span>{participation ? t('Active') : t('Hours')}</span><span>{t('Staked')}</span><span></span></div>
        {#each ranking as c (c.id)}
          <div class="row ranked" class:yours={c.id === crew?.id}>
            <span class="rank">{['🥇', '🥈', '🥉'][c.rank! - 1] ?? c.rank}</span>
            <span class="who"><Emblem emblem={c.emblem} colour={c.colour} size={34} animated={c.animated}/>
              <span><b>{c.name}<em>{'L' + c.level}</em>{#if !c.public}<em class="lock"><Lock size={10}/>{t('Private')}</em>{/if}</b>{#if c.motto}<small>{c.motto}</small>{/if}</span></span>
            <span class="hours"><span class="bar"><i style:width={(c.members / c.seats) * 100 + '%'}></i></span><b>{c.members}/{c.seats}</b></span>
            <span class="num">{c.goals_met}/7</span>
            <span class="num strong">{#if participation}{Math.round(100 * (c.active ?? 0) / c.members)}%<small>{c.active}/{c.members}</small>{:else}{format('{0} h', c.hours)}{/if}</span>
            <span class="num">{units(c.staked)}</span>
            <span class="go">{#if !crew && c.slug && !c.full}<button class="action primary" disabled={busy || !viewer} onclick={() => { boardView = false; join(c as CrewSummary); }}>{t('Join')}</button>{/if}</span>
          </div>
        {/each}
      {:else}
        <p class="empty">{unavailable ? t('Crews aren’t open on Orien Network yet.') : participation ? t('No crews have qualified for participation yet.') : t('No public crews yet. Start the first one.')}</p>
      {/if}
    </div>
  {:else if crew && page}
    <div class="body">
      <main>
        <section class="hero">
          <Emblem emblem={crew.emblem} colour={crew.colour} size={66} animated={crew.animated}/>
          <div class="title">
            <h2>{crew.name}<span class="level">{format('Level {0}', crew.level)}</span>{#if crew.tag}<span class="tag">{crew.tag}</span>{/if}</h2>
            <p>{crew.public ? t('Public crew') : t('Private crew')} · {format('#{0} of {1} crews this week', crew.rank ?? 1, crew.crews ?? 1)}{' · '}{format('{0} of {1} seats', crew.members, crew.seats)}{#if crew.founder}{' · '}{format('started by {0} on {1}', crew.founder, days.format(new Date(crew.created * 1000)))}{/if}</p>
            {@render boardLink()}
            {#if crew.motto}<p class="motto">{crew.motto}</p>{/if}
          </div>
          <div class="faces">
            {#each (page.members ?? []).slice(0, 6) as m (m.id)}<Avatar name={m.name} file={m.picture} id={m.id} look={m.look} load={client.picture} size={30}/>{/each}
            {#if crew.members > 6}<small>+{crew.members - 6}</small>{/if}
          </div>
        </section>
        <section class="stats">
          <div><small>{t('Mined this week')}</small><b>{whole(crew.mined)}<span>ORN</span></b></div>
          <div><small>{t('Hours mined')}</small><b>{crew.hours}<span>h</span></b></div>
          <div><small>{t('Staked now')}</small><b>{whole(crew.staked)}<span>ORN</span></b><span class="pills"><em>{t('Stakers')} {stakers}</em><em>{validators(crew.validators)}</em></span></div>
          <div><small>{t('Mining now')}</small><b>{crew.mining}<span>{format('of {0}', crew.members)}</span></b></div>
          <div><small>{t('Goals completed, all time')}</small><b>{crew.goals_total ?? '—'}</b>{#if !crew.next_level}<em>{t('Top level')}</em>{:else if crew.next_level.left !== undefined}<em>{format('{0} more for Level {1}', crew.next_level.left, crew.next_level.level)}</em>{/if}</div>
          <div class="rays"><small>{t('Your Rays this week')}</small><b><Ray size={18}/>{page.rays_week}</b></div>
        </section>
        <section class="goals">
          <div class="head">
            <h3>{t('This week’s goals')}<small>{t('Repeat every week')}</small></h3>
            <small><Refresh size={13}/>{format('Resets {0} · {1}', local(page.week.ends), until(page.week.ends, now, format))}</small>
          </div>
          {#if crew.next_level?.left !== undefined}
            <p class="note">{t('Every weekly goal your crew completes counts toward its level. The total never resets.')}<br>
              <strong>{format('Goals left until Level {0}: {1}', crew.next_level.level, crew.next_level.left)}{' · '}{format('{0} seats', crew.next_level.seats)}{#if crew.next_level.level === 2}{' · '}{t('Crew tag')}{:else if crew.next_level.level === 4}{' · '}{t('Animated banner')}{/if}</strong></p>
          {/if}
          {#each page.goals ?? [] as g (g.goal)}
            {@const Icon = icons[g.goal]}
            {@const small = crew.members < 3 && g.goal !== 'recruit'}
            {@const unavailableGoal = small || (g.open !== undefined && g.open < 2) || (g.previous !== undefined && g.previous < 3)}
            <div class="goal" class:staking={staking(g.goal)}>
              <span class="glyph" class:won={!!g.met}><Icon size={17}/></span>
              <div class="what">
                <b>{t(goalText[g.goal][0])}</b>
                <small>{g.goal === 'stake_spread'
                  ? format(goalText.stake_spread[1], shareLimit(g.target))
                  : t(goalText[g.goal][1])}</small>
                {#if g.goal === 'together'}<small>{format('{0} members × 25 hours', crew.members)}</small>
                {:else if g.goal === 'stake_more'}
                  <small>{(g.previous ?? 0) < 3 ? t('Requires 3 active members last week.') : format('{0} active last week', g.previous ?? 0)}</small>
                {:else if g.goal === 'clock' && g.day}
                  <small>{g.met ? t('Day covered') : format('Today ends {0} · Best day {1}/24', local(g.day + 86400), g.best ?? 0)}</small>
                {/if}
                {#if g.perfect}<small class="won">{t('★ Perfect participation')}</small>{/if}
              </div>
              {#if staking(g.goal)}
                {@const short = g.done < g.target}
                <div class="track"><StakeChecks goal={g}/></div>
                <b class="count">
                  {#if g.met}{t('Goal complete')}
                  {:else if small}{t('Needs 3 members')}
                  {:else if g.goal === 'stake_hold' && (g.holders ?? 0) < 3}{t('More holders needed')}
                  {:else if g.goal === 'stake_hold' && short}{format('{0} more needed', format('{0} ORN', g.target - g.done))}
                  {:else if g.goal === 'stake_spread' && (g.open ?? 0) < 2}{t('Waiting for a week with at least 2 validators.')}
                  {:else if short}{format('{0} of {1} validators', g.done, g.target)}
                  {:else if g.goal === 'stake_spread' && !g.balanced}
                    <span class="attention">{g.validator_stakes?.[0]
                      ? format('Over the limit · {0}', validatorLabel(g.validator_stakes[0], g.validator_stakes))
                      : t('One validator is above the limit.')}</span>
                  {:else}{t('On track')}<small>{t('Stake confirmed at reset')}</small>{/if}
                </b>
              {:else}
                <span class="track">
                  {#if g.slots}
                    <span class="segs" role="img" aria-label={g.slots.map((slot,h) => h + ' UTC · ' + t(slotNames[slot])).join(', ')}>
                      {#each g.slots as slot,h}<i class={slot} title={h + ':00 UTC · ' + local(g.day! + h * 3600) + ' · ' + t(slotNames[slot])}></i>{/each}
                    </span>
                    <small>00 – 23 UTC · {t('Missed')} {g.slots.flatMap((slot,h) => slot === 'missed' ? [h] : []).join(', ') || '—'}</small>
                  {:else if !g.met && unavailableGoal}
                    <small>{small ? t('Needs 3 members') : t('Unavailable this week')}</small>
                  {:else}
                    <span class="bar" class:met={!!g.met}><i style:width={(g.met ? 100 : Math.min(100, g.done * 100 / Math.max(1, g.target))) + '%'}></i></span>
                    {#if !g.met && (g.confirmed ?? g.done) < g.done}
                      <small>{t('Stake confirmed at reset')}</small>
                    {/if}
                  {/if}
                </span>
                <b class="count">{g.goal === 'recruit' ? format('{0} of {1}', Math.min(g.done, 1), 1) : goalLine(g)}</b>
              {/if}
              {@render reward(g)}
              {#if g.bonus}
                <div class="bonus">
                  <small>{g.goal === 'recruit' ? t('Welcome 3 newcomers') : t('3 of last week’s newcomers return')} · {Math.min(g.bonus.done, g.bonus.target)}/{g.bonus.target}
                    {#if (g.bonus.previous ?? 3) < 3} · {t('Unavailable this week')}{/if}
                  </small>
                  {@render reward(g.bonus)}
                </div>
              {/if}
              {#if g.milestone}
                <div class="bonus"><small>{format('Monthly badge · Add {0} ORN by {1} and hold through reset. {2} ORN added.', g.milestone.target, local(g.milestone.deadline), g.milestone.done)}</small></div>
              {/if}
            </div>
          {/each}
          <p class="note">{t('Mine 3 hours or keep 100 ORN staked all week to qualify. For new members, stake counts from joining. Join before a goal is met to earn its Rays.')}</p>
          <p class="note">{format('Up to {0} Rays a week including invites. Every completed goal helps the crew level up and open more seats.', page.weekly_cap)}</p>
        </section>
        <section class="members">
          <h3>{t('Members')}<small>{crew.members}</small></h3>
          <div class="row m labels"><span>{t('Member')}</span><span>{t('Hours this week')}</span><span>ORN</span><span>{t('Staked')}</span><span>{t('Now')}</span></div>
          {#each page.members ?? [] as m (m.id)}
            <div class="row m">
              <span class="who">
                <Avatar name={m.name} file={m.picture} id={m.id} look={m.look} load={client.picture} size={34}/>
                <span><b>{m.name}{#if m.new_miner === 'mining' || m.new_miner === 'counted'}<em>{t('NEW')}</em>{/if}</b>
                  <small>{m.founder ? t('Founder') : m.captain ? t('Captain') : m.brought ? format('Invited {0} newcomers', m.brought) : m.invited_by ? format('Invited by {0}', m.invited_by) : ''}</small></span>
              </span>
              <span class="hours"><span class="bar"><i style:width={(m.hours / topHours) * 100 + '%'}></i></span><b>{format('{0} h', m.hours)}</b></span>
              <span class="num mined" data-unit="ORN">{units(m.mined)}</span>
              <span class="num staked" data-unit={t('Staked')}>{units(m.staked)}{#if m.validators > 0}<small>{validators(m.validators)}</small>{/if}</span>
              <span class="now" class:on={m.mining}>{m.mining ? t('Mining') : t('Idle')}</span>
            </div>
          {/each}
        </section>
      </main>
    </div>
  {:else}
    <div class="body find">
      <main>
        <section class="intro">
          <div class="public-title"><h2>{t('Public crews')}</h2>{@render boardLink()}</div>
          <p>{t('Join one with a free seat, or start your own. Private crews are invite-only and don’t show here.')}</p>
        </section>
        <div class="tools">
          <label class="search"><Search size={15}/><input bind:value={term} placeholder={t('Search crews')} aria-label={t('Search crews')}
            oninput={() => void loadList()}/></label>
          <button class:on={!seatsOnly} onclick={() => seatsOnly = false}>{t('All')}</button>
          <button class:on={seatsOnly} onclick={() => seatsOnly = true}>{t('Has seats')}</button>
          <small>{t('Sorted by this week’s rank')}</small>
        </div>
        {#if shown.length}
          <div class="row list labels"><span>{t('Crew')}</span><span>{t('Members')}</span><span>{t('Now')}</span><span>{t('Hours')}</span><span>{t('Staked')}</span><span>#</span><span></span></div>
        {/if}
        {#each shown as c (c.id)}
          <div class="row list">
            <span class="who"><Emblem emblem={c.emblem} colour={c.colour} size={34} animated={c.animated}/>
              <span><b>{c.name}<em>{'L' + c.level}</em></b>{#if c.motto}<small>{c.motto}</small>{/if}</span></span>
            <span class="hours"><span class="bar"><i style:width={(c.members / c.seats) * 100 + '%'}></i></span><b>{c.members}/{c.seats}</b></span>
            <span class="now" class:on={c.mining > 0}>{c.mining}</span>
            <span class="num strong">{format('{0} h', c.hours)}</span>
            <span class="num">{units(c.staked)}</span>
            <span class="num">{c.rank}</span>
            <span class="go">{#if c.full}<span class="full">{t('Full')}</span>
              {:else}<button class="action primary" disabled={busy || !viewer} onclick={() => join(c)}>{t('Join')}</button>{/if}</span>
          </div>
        {:else}
          <p class="empty">{unavailable ? t('Crews aren’t open on Orien Network yet.') : term ? t('No public crew has that name.') : t('No public crews yet. Start the first one.')}</p>
        {/each}
      </main>
      <aside class="start">
        <h2>{t('Have an invite link?')}</h2>
        <div class="paste" bind:this={pasteField}>
          <input bind:value={pasted} placeholder="orien.network/c/…" aria-label={t('Invite link')}/>
          <button class="action" disabled={!code || busy || !viewer} onclick={joinLink}>{t('Join')}</button>
        </div>
        <h2 class="gap">{t('Start a crew')}</h2>
        {#if !viewer}
          <p class="note">{t('Sign in to Orien Network to start or join a crew.')}</p>
          {#if signIn}<button class="action" onclick={signIn}>{t('Sign in')}</button>{/if}
        {:else}
          <form onsubmit={start}>
            <label>{t('Name')}<input bind:value={name} maxlength="24" placeholder={t('Your crew’s name')}/></label>
            <span class="label">{t('Emblem')}</span>
            {@render emblemPicker(emblem, colour, e => emblem = e)}
            <span class="label">{t('Crew colour')}</span>
            {@render colourPicker(emblem, colour, page?.colours ?? crewColours, c => colour = c)}
            <span class="label">{t('Who can join')}</span>
            <button type="button" class="choice" class:on={open} onclick={() => open = true}><Globe size={15}/>
              <span><b>{t('Public')}</b><small>{t('Listed here. Anyone signed in can press Join while there are seats.')}</small></span></button>
            <button type="button" class="choice" class:on={!open} onclick={() => open = false}><Lock size={15}/>
              <span><b>{t('Private')}</b><small>{t('Not listed. People join only with a member’s invite link.')}</small></span></button>
            <p class="note">{t('Only new accounts joining by invite count toward Welcome new members.')}</p>
            {#if page?.reason}<p class="note warn">{tr(page.reason)}</p>{/if}
            <button class="action primary wide" type="submit" disabled={busy || !name.trim() || page?.can_start === false}><Flag size={15}/>{t('Start crew')}</button>
          </form>
        {/if}
      </aside>
    </div>
  {/if}
  {#if problem}<Toast edge="bottom"><p class="problem" role="alert">{problem}<button class="icon" aria-label={t('Close')} onclick={() => problem = ''}><X size={14}/></button></p></Toast>{/if}
</div>

{#if inviting && page?.crew}
  <Invite {page} picture={client.picture} close={() => inviting = false}/>
{/if}
{#if editing && page?.crew}
  {@const c = page.crew}
  <Modal title={t('Crew settings')} size={page.captain ? 'xl' : 'lg'} close={() => editing = false}>
    {#if page.captain}
      <div class="settings-grid">
        <div class="settings">
          <label>{t('Name')}<input value={c.name} maxlength="24" onchange={e => act(() => client.request(viewer!, { kind: 'crew_edit', name: e.currentTarget.value }))}/></label>
          <label>{t('Motto')}<input value={c.motto} maxlength="80" onchange={e => act(() => client.request(viewer!, { kind: 'crew_edit', motto: e.currentTarget.value }))}/></label>
          <span class="label">{t('Who can join')}</span>
          <div class="pair">
            <button class="choice" class:on={c.public} onclick={() => act(() => client.request(viewer!, { kind: 'crew_edit', public: true }))}><Globe size={15}/><b>{t('Public')}</b></button>
            <button class="choice" class:on={!c.public} onclick={() => act(() => client.request(viewer!, { kind: 'crew_edit', public: false }))}><Lock size={15}/><b>{t('Private')}</b></button>
          </div>
          {#if c.level >= 2}
            <label>{t('Crew tag')}<input value={c.tag ?? ''} maxlength="4" onchange={e => act(() => client.request(viewer!, { kind: 'crew_edit', tag: e.currentTarget.value }))}/></label>
          {/if}
        </div>
        <div class="settings appearance">
          <span class="label">{t('Emblem')}</span>
          {@render emblemPicker(c.emblem, c.colour, e => act(() => client.request(viewer!, { kind: 'crew_edit', emblem: e })))}
          <span class="label">{t('Crew colour')}</span>
          {@render colourPicker(c.emblem, c.colour, page.colours, colour => act(() => client.request(viewer!, { kind: 'crew_edit', colour })))}
        </div>
      </div>
      {#if page.members?.some(m => !m.you)}
        <div class="settings roster">
          <span class="label">{t('Members')}</span>
          {#each (page.members ?? []).filter(m => !m.you) as m (m.id)}
            <div class="member">
              <Avatar name={m.name} file={m.picture} id={m.id} look={m.look} load={client.picture} size={28}/><b>{m.name}</b>
              <button class="action" disabled={busy} onclick={() => act(() => client.request(viewer!, { kind: 'crew_member', id: m.id, remove: false, captain: !m.captain }))}>{m.captain ? t('Remove captain') : t('Make captain')}</button>
              {#if !m.captain}<button class="action" disabled={busy} onclick={() => act(() => client.request(viewer!, { kind: 'crew_member', id: m.id, remove: true }))}>{t('Remove')}</button>{/if}
            </div>
          {/each}
        </div>
      {/if}
    {:else}
      <p class="note">{t('Only the crew’s captains can change its name, emblem or who can join.')}</p>
    {/if}
    <!-- Last thing in the list, under the members: reached by scrolling, never pinned. -->
    <div class="leave">
      <button class="action danger" disabled={busy} onclick={async () => { await act(() => client.request(viewer!, { kind: 'crew_leave' })); editing = false; }}>{t('Leave crew')}</button>
      <p class="note">{t('After leaving, you can join or start another crew in 7 days.')}</p>
    </div>
  </Modal>
{/if}

<style>
  .crew { display: flex; flex-direction: column; height: 100%; min-height: 0; position: relative; }
  header { display: flex; align-items: center; gap: 10px; flex: none; height: 50px; padding: 0 20px 0 var(--traffic, 26px); border-bottom: 1px solid var(--stroke); white-space: nowrap; }
  h1 { display: flex; align-items: center; gap: 8px; font-size: 13px; font-weight: 540; }
  header b { display: flex; align-items: center; gap: 8px; font-size: 13px; font-weight: 540; overflow: hidden; text-overflow: ellipsis; }
  .sep { color: var(--quiet); }
  .drag { flex: 1; align-self: stretch; }
  .seats { color: var(--dim); font-size: 12.5px; }
  .center { flex: 1; display: grid; place-items: center; }
  .body { flex: 1; min-height: 0; margin-left: var(--inset, 0px); display: grid; grid-template-columns: minmax(0, 1fr); --pad: clamp(20px, 3vw, 52px); }
  .public-title { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; }
  .title .board-link { margin-top: 12px; }
  .body.find { grid-template-columns: minmax(0, 1fr) clamp(300px, 27vw, 400px); }
  main { overflow: auto; min-height: 0; padding-bottom: 40px; container: crew / inline-size; }
  section { border-bottom: 1px solid var(--stroke); }
  .hero { display: flex; align-items: center; gap: 22px; padding: 28px var(--pad); }
  .title { flex: 1; min-width: 0; }
  h2 { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 12px; font-size: 26px; font-weight: 650; letter-spacing: -.01em; }
  .level { font-size: 12.5px; font-weight: 600; padding: 2px 9px; border-radius: 6px; background: linear-gradient(135deg, #d9c8ff, #ff9dc4); color: #17131f; }
  .tag { font-size: 12px; font-weight: 650; padding: 2px 7px; border-radius: 6px; border: 1px solid var(--stroke); color: var(--dim); }
  .title p { color: var(--dim); font-size: 13.5px; margin-top: 6px; }
  .title .motto { color: var(--ink); }
  .faces { display: flex; align-items: center; }
  .faces :global(> *) { margin-left: -8px; }
  .faces small { margin-left: 8px; color: var(--dim); }
  /* Six figures: one row when there's room, else three or two a row.
     Nothing is cut short: labels wrap, figures keep their size. */
  .stats { display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); }
  /* Each tile spans three shared rows (label, figure, note), so figures
     line up across a row even when one label wraps. */
  .stats > div { min-width: 0; padding: 20px 18px; border-left: 1px solid var(--stroke); display: grid; grid-row: span 3; grid-template-rows: subgrid; row-gap: 0; }
  .stats > div > * { align-self: start; justify-self: start; }
  .stats > div > small { align-self: end; }
  .stats > div:nth-child(6n + 1) { border-left: 0; padding-left: var(--pad); }
  .stats > div:nth-child(6n) { padding-right: var(--pad); }
  @container crew (max-width: 960px) {
    .stats { grid-template-columns: repeat(3, minmax(0, 1fr)); }
    .stats > div:nth-child(n) { border-left: 1px solid var(--stroke); padding: 20px 18px; }
    .stats > div:nth-child(3n + 1) { border-left: 0; padding-left: var(--pad); }
    .stats > div:nth-child(3n) { padding-right: var(--pad); }
    .stats > div:nth-child(n + 4) { border-top: 1px solid var(--stroke); }
  }
  @container crew (max-width: 520px) {
    .stats { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .stats > div:nth-child(n) { border-left: 1px solid var(--stroke); border-top: 0; padding: 18px 16px; }
    .stats > div:nth-child(2n + 1) { border-left: 0; padding-left: var(--pad); }
    .stats > div:nth-child(2n) { padding-right: var(--pad); }
    .stats > div:nth-child(n + 3) { border-top: 1px solid var(--stroke); }
  }
  .stats small { display: block; color: var(--dim); font-size: 12.5px; line-height: 1.35; }
  .members small { color: var(--dim); font-size: 12.5px; }
  .stats b { display: flex; align-items: baseline; gap: 5px; margin-top: 6px; font-size: 24px; font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .stats b span { font-size: 13px; color: var(--dim); font-weight: 500; }
  .stats .rays b { align-items: center; gap: 7px; color: #f3d9a0; }
  .stats .pills { display: flex; flex-wrap: wrap; gap: 5px; margin-top: 8px; }
  .stats em { display: inline-block; margin-top: 8px; padding: 2px 9px; border: 0; border-radius: 999px; background: var(--selected); color: var(--quiet);
    font-size: 11.5px; font-weight: 550; line-height: 1.45; }
  .stats .pills em { margin: 0; white-space: nowrap; }
  .goals .head h3 { padding: 0; }
  .goals .head, h3 { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 20px var(--pad) 14px; }
  h3 { justify-content: flex-start; font-size: 14px; font-weight: 600; }
  h3 small { color: var(--dim); font-weight: 450; font-size: 13px; }
  .head > small { display: flex; align-items: center; gap: 6px; color: var(--dim); font-size: 12.5px; }
  .goal { display: grid; grid-template-columns: 34px minmax(0, 1fr) minmax(80px, 210px) 150px 140px; align-items: center; gap: 16px; padding: 14px var(--pad); border-top: 1px solid var(--divider); }
  @container (min-width: 761px) {
    .goal.staking { grid-template-columns: 34px minmax(0, 1fr) minmax(270px, 1.25fr) 110px 105px; }
  }
  /* Narrow column: title and
     reward on top, progress under the title, so nothing gets squeezed. */
  .goals { container-type: inline-size; }
  @container (max-width: 760px) {
    .goal { grid-template-columns: 34px minmax(0, 1fr) auto; row-gap: 10px; }
    .goal > .glyph { grid-row: 1 / span 2; align-self: start; }
    .goal > .what { grid-column: 2; grid-row: 1; }
    .goal > .reward, .goal > .paid { grid-column: 3; grid-row: 1; }
    .goal > .track { grid-column: 2; grid-row: 2; }
    .goal > .count { grid-column: 3; grid-row: 2; }
  }
  .glyph { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 9px; border: 1px solid var(--stroke); color: var(--dim); }
  .what b, .who b { display: block; font-size: 14px; font-weight: 600; }
  .what small { display: block; margin-top: 2px; color: var(--dim); font-size: 12.5px; }
  .sorting { display: flex; flex-wrap: wrap; gap: 6px; margin: 12px 0; }
  .bonus { grid-column: 2 / -1; display: flex; align-items: center; justify-content: space-between; gap: 8px; color: var(--dim); }
  .bonus small { font-size: 12.5px; }
  .goal .won { color: #7fe0b5; }
  .goal .attention { color: #eeb678; }
  .segs { display: flex; gap: 2px; }
  .segs i { flex: 1; height: 12px; border-radius: 3px; background: var(--surface); }
  .segs i.covered { background: #7fe0b5; }
  .segs i.missed { background: #eeb678; }
  .segs i.unrecorded { background: var(--dim); }
  .bar { display: block; flex: 1; height: 5px; border-radius: 3px; background: var(--surface); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 3px; background: linear-gradient(90deg, #c9b8ff, #ff9dc4); }
  .bar.met i { background: #7fe0b5; }
  .track { display: flex; flex-direction: column; gap: 7px; min-width: 0; }
  .track .bar { flex: none; }
  .track small { color: var(--dim); font-size: 11.5px; line-height: 1.35; }
  .count small { display: block; font-size: 11.5px; color: var(--dim); font-weight: 400; }
  .count { overflow-wrap: anywhere; text-align: right; font-size: 13.5px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .reward, .paid { justify-self: end; flex: none; display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; text-align: right; white-space: nowrap; }
  .reward { padding: 5px 11px; border-radius: 999px; border: 1px solid #6b5426; background: #1c160b; color: #f3d9a0; }
  .paid { color: #7fe0b5; }
  .note { padding: 0 var(--pad) 14px; color: var(--dim); font-size: 12.5px; line-height: 1.45; }
  .goals .note:first-of-type { padding-top: 4px; }
  .note strong { color: var(--ink); font-weight: 600; }
  .members { border-bottom: 0; }
  .row { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(120px, 1.2fr) 80px 96px 90px; align-items: center; gap: 16px; padding: 12px var(--pad); border-top: 1px solid var(--divider); }
  .row.labels { color: var(--dim); font-size: 12.5px; padding-top: 10px; padding-bottom: 10px; }
  .row.labels span:nth-child(n+3) { text-align: right; }
  .who { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .who > span { min-width: 0; }
  .who b { display: flex; align-items: center; gap: 8px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .who small { display: block; margin-top: 2px; line-height: 1.35; }
  em { font-style: normal; font-size: 10.5px; font-weight: 650; padding: 1px 6px; border-radius: 5px; border: 1px solid var(--stroke); color: var(--dim); }
  .hours { display: flex; align-items: center; gap: 12px; }
  .hours b { min-width: 52px; text-align: right; font-size: 13.5px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .num { text-align: right; font-variant-numeric: tabular-nums; font-size: 13.5px; }
  .ranked .strong small { display: block; font-weight: 450; color: var(--dim); }
  .num.staked { min-width: 0; }
  .num.staked small { display: block; margin-top: 2px; font-size: 12px; white-space: nowrap; }
  /* Narrow: each member on two lines, figures labelled since the column
     heads are gone. */
  @container crew (max-width: 680px) {
    .row.m.labels { display: none; }
    .row.m { grid-template-columns: minmax(0, 1fr) auto auto; grid-template-areas: 'who who now' 'hours mined staked'; row-gap: 10px; column-gap: 20px; }
    .row.m > .who { grid-area: who; }
    .row.m > .hours { grid-area: hours; }
    .row.m > .mined { grid-area: mined; }
    .row.m > .staked { grid-area: staked; }
    .row.m > .now { grid-area: now; }
    .row.m > .num::before { content: attr(data-unit); display: block; color: var(--dim); font-size: 11.5px; }
  }
  .now { justify-self: end; color: var(--dim); font-size: 13px; display: inline-flex; align-items: center; gap: 7px; }
  .now.on::before { content: ''; width: 7px; height: 7px; border-radius: 50%; background: #7fe0b5; }
  .intro { padding: 28px var(--pad) 22px; }
  .intro p { color: var(--dim); font-size: 13.5px; margin-top: 8px; }
  .tools { display: flex; align-items: center; gap: 8px; padding: 14px var(--pad); border-bottom: 1px solid var(--stroke); }
  .tools > button { padding: 6px 11px; border-radius: 7px; font-size: 13px; color: var(--dim); }
  .tools > button.on { background: var(--surface); color: var(--ink); font-weight: 600; }
  .tools small { margin-left: auto; color: var(--dim); font-size: 12.5px; }
  .search { display: flex; flex-direction: row; align-items: center; gap: 8px; width: clamp(160px, 18vw, 240px); padding: 0 10px; min-height: 34px; border: 1px solid var(--stroke); border-radius: 8px; color: var(--dim); }
  .search input { flex: 1; min-width: 0; min-height: 0; padding: 0; border: 0; outline: none; color: var(--ink); font-size: 13px; background: none; }
  .row.list { grid-template-columns: minmax(0, 1fr) 150px 52px 76px 84px 40px 72px; gap: 18px; padding-block: 10px; }
  .row.ranked { grid-template-columns: 36px minmax(0, 1fr) 140px 56px 108px 84px 72px; gap: 18px; padding-block: 10px; }
  :is(.list, .ranked).labels { position: sticky; top: 0; z-index: 1; background: var(--background); border-top: 0; padding-block: 9px; font-size: 12px; }
  :is(.list, .ranked).labels span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  :is(.list, .ranked).labels span:nth-child(n+2) { text-align: right; }
  .row.list.labels span:first-child { text-align: left; padding-left: 46px; }
  .row.ranked.labels span:nth-child(2) { text-align: left; padding-left: 46px; }
  .row.ranked.labels span:first-child { text-align: center; }
  .rank { text-align: center; font-size: 15px; font-variant-numeric: tabular-nums; color: var(--dim); }
  .num.strong { color: var(--ink); font-weight: 600; }
  .body.board, .find main { align-content: start; }
  .board { overflow-y: auto; container: crew / inline-size; }
  .board .intro, .find .intro { padding-block: 22px 18px; border-bottom: 1px solid var(--stroke); }
  .row.yours { background: color-mix(in srgb, #8f7ad6 10%, transparent); }
  em.lock { display: inline-flex; align-items: center; gap: 3px; }
  .go { justify-self: end; }
  .full { padding: 6px 12px; border: 1px solid var(--stroke); border-radius: 8px; color: var(--dim); font-size: 13px; }
  .empty { padding: 24px var(--pad); color: var(--dim); font-size: 13.5px; }
  .start { border-left: 1px solid var(--stroke); overflow: auto; padding: 20px 22px 28px; display: flex; flex-direction: column; gap: 10px; }
  .start h2 { font-size: 14px; font-weight: 600; }
  .start h2.gap { margin-top: 18px; padding-top: 18px; border-top: 1px solid var(--stroke); }
  .start .note { padding: 0; }
  .warn { color: #f3d9a0 !important; }
  .paste { display: flex; gap: 8px; }
  .paste input, label input { flex: 1; min-width: 0; min-height: 38px; padding: 0 12px; border: 1px solid var(--stroke); border-radius: 9px; background: none; color: var(--ink); font-size: 13.5px; }
  .settings-grid { display: grid; grid-template-columns: minmax(0, 4fr) minmax(0, 5fr); gap: 22px; }
  .appearance { border-left: 1px solid var(--stroke); padding-left: 20px; }
  .roster { border-top: 1px solid var(--stroke); padding-top: 16px; }
  .settings .emblems { max-height: 188px; }
  .settings .pair { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .settings .choice { padding: 10px; align-items: center; justify-content: center; gap: 6px; overflow-wrap: anywhere; }
  @media (max-width: 680px) {
    .settings-grid { grid-template-columns: minmax(0, 1fr); gap: 16px; }
    .appearance { border: 0; padding: 0; }
  }
  form, .settings { display: flex; flex-direction: column; gap: 10px; }
  label, .label { display: flex; flex-direction: column; gap: 7px; color: var(--dim); font-size: 12.5px; }
  .emblems { display: flex; flex-wrap: wrap; gap: 6px; max-height: 236px; overflow-y: auto; }
  .emblems.colours { gap: 3px; }
  .search.glyphs { width: 100%; }
  .emblems button { padding: 3px; border-radius: 10px; border: 1.5px solid transparent; }
  .emblems button.on { border-color: var(--ink); }
  .choice { display: flex; align-items: flex-start; gap: 10px; text-align: left; padding: 12px 14px; border: 1px solid var(--stroke); border-radius: 11px; color: var(--dim); }
  .choice.on { border-color: var(--accent, var(--ink)); background: var(--selected); color: var(--ink); }
  .choice b { display: block; color: var(--ink); font-size: 13.5px; font-weight: 600; }
  .choice small { display: block; margin-top: 3px; font-size: 12.5px; line-height: 1.4; }
  .pair { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .member { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; }
  .member b { flex: 1 1 100px; overflow-wrap: anywhere; font-size: 13.5px; font-weight: 550; }
  .leave { display: grid; gap: 8px; padding-top: 20px; border-top: 1px solid var(--stroke); }
  .leave .note { padding: 0; text-align: center; }
  /* Pastel red: the theme's soft red, with the page colour for the words. */
  .danger { width: 100%; min-height: 46px; border-radius: 13px; border-color: transparent; font-size: 14.5px; font-weight: 600;
    color: var(--background); background: var(--danger, #ff9d9d); }
  @media (min-width: 681px) {
    .leave { grid-template-columns: 1fr auto; align-items: center; gap: 20px; padding-top: 16px; }
    .leave .note { text-align: left; grid-column: 1; grid-row: 1; }
    .leave .danger { width: auto; min-height: 36px; border-radius: 9px; font-size: 13px; grid-column: 2; grid-row: 1; }
  }
  .danger:enabled:hover { background: color-mix(in srgb, var(--danger, #ff9d9d) 86%, white); }
  .danger:disabled { opacity: .45; }
  /* Desktop: Toast centres it on the whole window. Phone: it sits over the page. */
  :global(.phone) .problem { position: absolute; left: 50%; bottom: 18px; transform: translateX(-50%); }
  .problem { margin: 0; display: flex; align-items: center; gap: 8px; padding: 8px 8px 8px 14px; border-radius: 10px; background: var(--panel); border: 1px solid var(--stroke); font-size: 13px; max-width: 90%; }
  /* The lists go by their own width, not the window's: the sidebar and the invite column take their share first.
     A crew's name and motto keep their room; the lesser figures go before they do. */
  @container crew (max-width: 940px) {
    .row.list { grid-template-columns: minmax(0, 1fr) 150px 76px 72px; }
    .row.list > :is(:nth-child(3), :nth-child(5), :nth-child(6)) { display: none; }
    .row.ranked { grid-template-columns: 36px minmax(0, 1fr) 108px 84px 72px; }
    .row.ranked > :is(:nth-child(3), :nth-child(4)) { display: none; }
  }
  @container crew (max-width: 600px) {
    .row.list { grid-template-columns: minmax(0, 1fr) auto auto; }
    .row.list > .hours .bar, .row.list > :nth-child(4) { display: none; }
    .row.ranked { grid-template-columns: 26px minmax(0, 1fr) auto auto; gap: 12px; }
    .row.ranked > :nth-child(6) { display: none; }
    .tools { flex-wrap: wrap; }
  }
  @media (max-width: 900px) {
    /* One column that scrolls as one: the crews, then starting your own. */
    .body.find { display: block; overflow-y: auto; }
    .find :is(main, .start) { overflow: visible; }
    .start { border-left: 0; border-top: 1px solid var(--stroke); }
    .hero { flex-wrap: wrap; }
  }
  @media (max-width: 740px) { .seats { display: none; } }
</style>
