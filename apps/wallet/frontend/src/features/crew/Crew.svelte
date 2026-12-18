<script lang="ts">
  import { onDestroy, onMount, type Snippet } from 'svelte';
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
  import MessageCircle from '@lucide/svelte/icons/message-circle';
  import X from '@lucide/svelte/icons/x';
  import Ray from '../../components/Ray.svelte';
  import Loading from '../../components/Loading.svelte';
  import Modal from '../../components/Modal.svelte';
  import Avatar from '../messages/Avatar.svelte';
  import Emblem from './Emblem.svelte';
  import Invite from './Invite.svelte';
  import CrewChat from './CrewChat.svelte';
  import { crewColours, goalText, popularGlyphs, inviteCode, until } from './crew.ts';
  import { searchGlyphs } from './glyphs.ts';
  import { display } from '../../preferences.svelte.ts';
  import { problem as problemText, units, type CommunityClient, type CrewList, type CrewPage, type CrewSummary } from '../../services/community.ts';
  import type { Messenger } from '../../services/messages.ts';

  let { menu, banner, client, viewer, chat, openChat, signIn }: {
    menu: Snippet; banner?: Snippet<[boolean?, boolean?]>; client: CommunityClient; viewer?: number | null;
    chat?: Messenger; openChat: (group: number) => void; signIn?: () => void;
  } = $props();
  const { t, format, tr, settings } = display();
  const icons = { recruit: UserPlus, together: Pickaxe, clock: Clock, full_house: Users, stake_hold: Lock, stake_spread: Network, stake_more: TrendingUp };
  // Staking goals are settled once the week is over.
  const staking = (goal: string) => goal.startsWith('stake_');
  const validators = (n: number) => n === 1 ? t('1 validator') : format('{0} validators', n);
  let page = $state.raw<CrewPage | null>(null);
  let list = $state.raw<CrewList | null>(null);
  let loading = $state(true);
  /** Whole ORN, for the big figures: decimals don't fit there. */
  const whole = (value?: string | number) => Math.floor(Number(value || 0) / 1e9).toLocaleString();
  let problem = $state('');
  let busy = $state(false);
  let term = $state('');
  let seatsOnly = $state(false);
  let inviting = $state(false);
  // The leaderboard of every crew, in place of the page.
  let boardView = $state(false);
  // The Market has no crews yet (an older server).
  let unavailable = $state(false);
  let editing = $state(false);
  let now = $state(Date.now() / 1000);
  // Starting a crew.
  let name = $state('');
  let emblem = $state('moon');
  let colour = $state('violet');
  let glyphTerm = $state('');
  let open = $state(true);
  // Joining by a pasted link.
  let pasted = $state('');
  let width = $state(window.innerWidth);
  let timer: ReturnType<typeof setInterval>;
  const days = $derived(new Intl.DateTimeFormat(settings.language, { day: 'numeric', month: 'short' }));
  const crew = $derived(page?.crew ?? null);
  const shown = $derived((list?.crews ?? []).filter(c => !seatsOnly || !c.full));
  const topHours = $derived(Math.max(1, ...(page?.members ?? []).map(m => m.hours)));
  const code = $derived(inviteCode(pasted));

  async function load() {
    if (!viewer) { loading = false; await loadList(); return; }
    try { page = await client.request(viewer, { kind: 'crew' }); problem = ''; unavailable = false; }
    // Before the Market has crews, say so quietly instead of an error.
    catch (e) { if (page) problem = t(problemText(e)); else unavailable = true; }
    if (!page?.crew) await loadList();
    loading = false;
  }
  async function loadList() {
    try { list = await client.request(viewer ?? null, { kind: 'crews', term: term.trim() }); unavailable = false; }
    catch { unavailable = true; }
  }
  onMount(() => {
    void load();
    timer = setInterval(() => { now = Date.now() / 1000; if (!document.hidden && !busy) void load(); }, 60_000);
  });
  onDestroy(() => clearInterval(timer));
  export function home() { inviting = false; editing = false; boardView = false; void load(); }
  export function leaderboard() { inviting = false; editing = false; boardView = true; void loadList(); }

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
    if (term.trim()) return searchGlyphs(term, popularGlyphs);
    return popularGlyphs.includes(selected) ? popularGlyphs : [...popularGlyphs, selected];
  }
  function goalLine(g: NonNullable<CrewPage['goals']>[number]) {
    if (g.goal === 'together') return format('{0} of {1} h', g.done, g.target);
    if (g.goal === 'clock') return format('{0} of 24', g.done);
    if (g.goal === 'full_house') return format('{0} of {1} today', g.done, g.target);
    if (g.goal === 'stake_hold' || g.goal === 'stake_more') return format('{0} of {1} ORN', g.done, g.target);
    if (g.goal === 'stake_spread') return format('{0} of {1} validators', g.done, g.target);
    return format('{0} of {1}', g.done, g.target);
  }
</script>

<svelte:window bind:innerWidth={width}/>

{#snippet emblemPicker(selected: string, tint: string | null | undefined, pick: (e: string) => void)}
  <label class="search glyphs"><Search size={15}/><input bind:value={glyphTerm} placeholder={t('Search glyphs')} aria-label={t('Search glyphs')}/></label>
  <div class="emblems" role="radiogroup" aria-label={t('Emblem')}>
    {#each glyphChoices(selected, glyphTerm) as e (e)}
      <button type="button" role="radio" aria-checked={selected === e} aria-label={e} title={e} class:on={selected === e} onclick={() => pick(e)}>
        <Emblem emblem={e} colour={tint} size={34}/>
      </button>
    {:else}
      <p class="note">{t('No glyph has that name.')}</p>
    {/each}
  </div>
{/snippet}

{#snippet colourPicker(glyph: string, selected: string | null | undefined, colours: string[], pick: (c: string) => void)}
  <div class="emblems" role="radiogroup" aria-label={t('Crew colour')}>
    {#each colours as c}
      <button type="button" role="radio" aria-checked={selected === c} aria-label={c} class:on={selected === c} onclick={() => pick(c)}>
        <Emblem emblem={glyph} colour={c} size={30}/>
      </button>
    {/each}
  </div>
{/snippet}

<div class="crew">
  <header data-tauri-drag-region>
    {@render menu()}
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
    <button class="action" class:on={boardView} aria-pressed={boardView} onclick={() => boardView ? home() : leaderboard()}><Trophy size={15}/>{t('Leaderboard')}</button>
    {#if crew && page && !boardView}
      <span class="chip" title={format('+{0} Rays from your crew this week', page.rays_week)}><Ray size={14}/><span class="long">{format('+{0} Rays from your crew this week', page.rays_week)}</span><span class="short">+{page.rays_week}</span></span>
      <small class="seats">{format('{0} of {1} seats', crew.members, crew.seats)}</small>
      <button class="icon" title={t('Crew settings')} aria-label={t('Crew settings')} onclick={() => editing = true}><Sliders size={16}/></button>
      <button class="action primary" onclick={() => inviting = true}><UserPlus size={15}/>{t('Invite')}</button>
    {:else if !loading && !crew}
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
        <p>{t('Every crew, public and private, ranked by hours mined this week. Resets Monday 00:00 UTC.')}</p>
      </section>
      {#if list?.board?.length}
        <div class="row ranked labels"><span>#</span><span>{t('Crew')}</span><span>{t('Members')}</span><span>{t('Goals')}</span><span>{t('Hours')}</span><span>{t('Staked')}</span><span></span></div>
        {#each list.board as c (c.id)}
          <div class="row ranked" class:yours={c.id === crew?.id}>
            <span class="rank">{['🥇', '🥈', '🥉'][c.rank! - 1] ?? c.rank}</span>
            <span class="who"><Emblem emblem={c.emblem} colour={c.colour} size={34} animated={c.animated}/>
              <span><b>{c.name}<em>{'L' + c.level}</em>{#if !c.public}<em class="lock"><Lock size={10}/>{t('Private')}</em>{/if}</b>{#if c.motto}<small>{c.motto}</small>{/if}</span></span>
            <span class="hours"><span class="bar"><i style:width={(c.members / c.seats) * 100 + '%'}></i></span><b>{c.members}/{c.seats}</b></span>
            <span class="num">{c.goals_met}/7</span>
            <span class="num strong">{format('{0} h', c.hours)}</span>
            <span class="num">{units(c.staked)}</span>
            <span class="go">{#if !crew && c.slug && !c.full}<button class="action primary" disabled={busy || !viewer} onclick={() => { boardView = false; join(c as CrewSummary); }}>{t('Join')}</button>{/if}</span>
          </div>
        {/each}
      {:else}
        <p class="empty">{unavailable ? t('Crews aren’t open on Orien Network yet.') : t('No public crews yet. Start the first one.')}</p>
      {/if}
    </div>
  {:else if crew && page}
    <div class="body" class:chat={!!chat && !!crew.group && width >= 1180}>
      <main>
        <section class="hero">
          <Emblem emblem={crew.emblem} colour={crew.colour} size={66} animated={crew.animated}/>
          <div class="title">
            <h2>{crew.name}<span class="level">{format('Level {0}', crew.level)}</span>{#if crew.tag}<span class="tag">{crew.tag}</span>{/if}</h2>
            <p>{crew.public ? t('Public crew') : t('Private crew')} · {format('#{0} of {1} crews this week', crew.rank ?? 1, crew.crews ?? 1)}{#if crew.founder}{' · '}{format('started by {0} on {1}', crew.founder, days.format(new Date(crew.created * 1000)))}{/if}</p>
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
          <div><small>{t('Staked')}</small><b>{whole(crew.staked)}<span>ORN</span></b><em>{validators(crew.validators)}</em></div>
          <div><small>{t('Mining now')}</small><b>{crew.mining}<span>{format('of {0}', crew.members)}</span></b></div>
          <div><small>{t('New miners, all time')}</small><b>{crew.recruits}</b><em>{crew.next_level ? format('{0} more for Level {1}', crew.next_level.recruits - crew.recruits, crew.next_level.level) : t('Top level')}</em></div>
        </section>
        <section class="goals">
          <div class="head">
            <h3>{t('This week’s goals')}<small>{t('Repeat every week')}</small></h3>
            <small><Refresh size={13}/>{format('Refresh Monday 00:00 UTC, {0}', until(page.week.ends, now, format))}</small>
          </div>
          {#each page.goals ?? [] as g (g.goal)}
            {@const Icon = icons[g.goal]}
            <div class="goal">
              <span class="glyph"><Icon size={17}/></span>
              <div class="what"><b>{t(goalText[g.goal][0])}</b><small>{t(goalText[g.goal][1])}</small></div>
              {#if g.goal === 'recruit'}
                <span class="segs">{#each Array(g.target) as _, i}<i class:on={i < g.done}></i>{/each}</span>
              {:else if staking(g.goal) && !g.met}
                <span class="track"><span class="bar"><i style:width={Math.min(100, g.target ? (g.done / g.target) * 100 : 0) + '%'}></i></span><small>{t('Paid when the week ends')}</small></span>
              {:else}
                <span class="bar" class:met={g.met}><i style:width={Math.min(100, g.target ? (g.done / g.target) * 100 : 0) + '%'}></i></span>
              {/if}
              <b class="count">{goalLine(g)}</b>
              {#if g.met}<span class="paid"><Check size={14}/>{format('{0} Rays paid', g.rays)}</span>
              {:else}<span class="reward"><Ray size={13}/>{format('{0} Rays each', g.rays)}</span>{/if}
            </div>
          {/each}
          {#if crew.members < 3}<p class="note">{t('Mine together, round the clock and full house start counting at 3 members.')}</p>{/if}
          <p class="note">{format('Rewards go to members who mined {0} hours or more that week, after the usual 3-day hold.', page.active_hours ?? 3)}</p>
        </section>
        <section class="members">
          <h3>{t('Members')}<small>{crew.members}</small></h3>
          <div class="row labels"><span>{t('Member')}</span><span>{t('Hours this week')}</span><span>ORN</span><span>{t('Staked')}</span><span>{t('Now')}</span></div>
          {#each page.members ?? [] as m (m.id)}
            <div class="row">
              <span class="who">
                <Avatar name={m.name} file={m.picture} id={m.id} look={m.look} load={client.picture} size={34}/>
                <span><b>{m.name}{#if m.new_miner === 'mining' || m.new_miner === 'counted'}<em>{t('NEW')}</em>{/if}</b>
                  <small>{m.founder ? t('Founder') : m.captain ? t('Captain') : m.brought ? format('Invited {0} new miners', m.brought) : m.invited_by ? format('Invited by {0}', m.invited_by) : ''}</small></span>
              </span>
              <span class="hours"><span class="bar"><i style:width={(m.hours / topHours) * 100 + '%'}></i></span><b>{format('{0} h', m.hours)}</b></span>
              <span class="num">{units(m.mined)}</span>
              <span class="num staked">{units(m.staked)}{#if m.validators > 0}<small>{validators(m.validators)}</small>{/if}</span>
              <span class="now" class:on={m.mining}>{m.mining ? t('Mining') : t('Idle')}</span>
            </div>
          {/each}
        </section>
        {#if chat && crew.group && width < 1180}
          <button class="action wide" onclick={() => openChat(crew.group!)}><MessageCircle size={15}/>{t('Open crew chat')}</button>
        {/if}
      </main>
      {#if chat && viewer && crew.group && width >= 1180}
        {#key crew.group}<CrewChat {chat} {viewer} group={crew.group} name={crew.name} open={() => openChat(crew.group!)}/>{/key}
      {/if}
    </div>
  {:else}
    <div class="body find">
      <main>
        <section class="intro">
          <h2>{t('Public crews')}</h2>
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
        <div class="paste">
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
            <p class="note">{t('You can switch later in crew settings. Either way, a new miner counts for the weekly goal only when they joined with a member’s link.')}</p>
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
  <Modal title={t('Crew settings')} close={() => editing = false}>
    {#if page.captain}
      <div class="settings">
        <label>{t('Name')}<input value={c.name} maxlength="24" onchange={e => act(() => client.request(viewer!, { kind: 'crew_edit', name: e.currentTarget.value }))}/></label>
        <label>{t('Motto')}<input value={c.motto} maxlength="80" onchange={e => act(() => client.request(viewer!, { kind: 'crew_edit', motto: e.currentTarget.value }))}/></label>
        <span class="label">{t('Emblem')}</span>
        {@render emblemPicker(c.emblem, c.colour, e => act(() => client.request(viewer!, { kind: 'crew_edit', emblem: e })))}
        <span class="label">{t('Crew colour')}</span>
        {@render colourPicker(c.emblem, c.colour, page.colours, colour => act(() => client.request(viewer!, { kind: 'crew_edit', colour })))}
        <span class="label">{t('Who can join')}</span>
        <div class="pair">
          <button class="choice" class:on={c.public} onclick={() => act(() => client.request(viewer!, { kind: 'crew_edit', public: true }))}><Globe size={15}/><b>{t('Public')}</b></button>
          <button class="choice" class:on={!c.public} onclick={() => act(() => client.request(viewer!, { kind: 'crew_edit', public: false }))}><Lock size={15}/><b>{t('Private')}</b></button>
        </div>
        {#if c.level >= 2}
          <label>{t('Crew tag')}<input value={c.tag ?? ''} maxlength="4" onchange={e => act(() => client.request(viewer!, { kind: 'crew_edit', tag: e.currentTarget.value }))}/></label>
        {/if}
        <span class="label">{t('Members')}</span>
        {#each (page.members ?? []).filter(m => !m.you) as m (m.id)}
          <div class="member">
            <Avatar name={m.name} file={m.picture} id={m.id} look={m.look} load={client.picture} size={28}/><b>{m.name}</b>
            <button class="action" disabled={busy} onclick={() => act(() => client.request(viewer!, { kind: 'crew_member', id: m.id, remove: false, captain: !m.captain }))}>{m.captain ? t('Remove captain') : t('Make captain')}</button>
            {#if !m.captain}<button class="action" disabled={busy} onclick={() => act(() => client.request(viewer!, { kind: 'crew_member', id: m.id, remove: true }))}>{t('Remove')}</button>{/if}
          </div>
        {/each}
      </div>
    {:else}
      <p class="note">{t('Only the crew’s captains can change its name, emblem or who can join.')}</p>
    {/if}
    {#snippet footer()}
      <button class="action danger" disabled={busy} onclick={async () => { await act(() => client.request(viewer!, { kind: 'crew_leave' })); editing = false; }}>{t('Leave crew')}</button>
      <p class="note">{t('After leaving, you can join or start another crew in 7 days.')}</p>
    {/snippet}
  </Modal>
{/if}

<style>
  .crew { display: flex; flex-direction: column; height: 100%; min-height: 0; position: relative; container: crew / inline-size; }
  .chip .short { display: none; }
  /* The top bar gives up words, never the crew's name: the Rays chip shortens, then the seat count goes. */
  @container crew (max-width: 1080px) { .chip .long { display: none; } .chip .short { display: inline; } }
  @container crew (max-width: 900px) { header .seats { display: none; } }
  header { display: flex; align-items: center; gap: 10px; flex: none; height: 50px; padding: 0 20px 0 var(--traffic, 26px); border-bottom: 1px solid var(--stroke); white-space: nowrap; }
  h1 { display: flex; align-items: center; gap: 8px; font-size: 13px; font-weight: 540; }
  header b { display: flex; align-items: center; gap: 8px; font-size: 13px; font-weight: 540; flex: none; }
  .sep { color: var(--quiet); }
  .drag { flex: 1; align-self: stretch; }
  .chip { display: inline-flex; align-items: center; gap: 6px; padding: 5px 11px; border-radius: 999px; font-size: 12.5px; border: 1px solid #6b5426; background: #1c160b; color: #f3d9a0; }
  .seats { color: var(--dim); font-size: 12.5px; }
  .center { flex: 1; display: grid; place-items: center; }
  .body { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); --pad: clamp(20px, 3vw, 52px); }
  .body.chat { grid-template-columns: minmax(0, 1fr) clamp(300px, 27vw, 400px); }
  .body.find { grid-template-columns: minmax(0, 1fr) clamp(300px, 27vw, 400px); }
  main { overflow: auto; min-height: 0; padding-bottom: 40px; container: page / inline-size; }
  section { border-bottom: 1px solid var(--stroke); }
  .hero { display: flex; align-items: center; gap: 22px; padding: 28px var(--pad); }
  .title { flex: 1; min-width: 0; }
  h2 { display: flex; align-items: center; gap: 12px; font-size: 26px; font-weight: 650; letter-spacing: -.01em; }
  .level { font-size: 12.5px; font-weight: 600; padding: 2px 9px; border-radius: 6px; background: linear-gradient(135deg, #d9c8ff, #ff9dc4); color: #17131f; }
  .tag { font-size: 12px; font-weight: 650; padding: 2px 7px; border-radius: 6px; border: 1px solid var(--stroke); color: var(--dim); }
  .title p { color: var(--dim); font-size: 13.5px; margin-top: 6px; }
  .title .motto { color: var(--ink); }
  .faces { display: flex; align-items: center; }
  .faces :global(> *) { margin-left: -8px; }
  .faces small { margin-left: 8px; color: var(--dim); }
  /* Five tiles a row, three on a narrower page, two on a phone; words wrap, nothing is cut off. Lines between tiles
     are shadows, so they follow however the tiles wrap; the section clips the outer ones. */
  .stats { display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); overflow: hidden; padding: 0 calc(var(--pad) - 20px); }
  .stats div { min-width: 0; padding: 20px; box-shadow: 1px 0 0 var(--stroke), 0 1px 0 var(--stroke); margin: 0 0 -1px; }
  .stats small, .stats em { overflow-wrap: anywhere; line-height: 1.35; }
  .stats small { display: block; }
  .stats small, .members small { color: var(--dim); font-size: 12.5px; }
  .stats b { display: block; margin-top: 6px; font-size: 24px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .stats em { display: block; width: fit-content; max-width: 100%; margin-top: 6px; font-style: normal; font-size: 12.5px; color: var(--dim); }
  .goals .head h3 { padding: 0; }
  .stats b span { font-size: 13px; color: var(--dim); font-weight: 500; margin-left: 5px; }
  .goals .head, h3 { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 20px var(--pad) 14px; }
  h3 { justify-content: flex-start; font-size: 14px; font-weight: 600; }
  h3 small { color: var(--dim); font-weight: 450; font-size: 13px; }
  .head > small { display: flex; align-items: center; gap: 6px; color: var(--dim); font-size: 12.5px; }
  .goal { display: grid; grid-template-columns: 34px minmax(0, 1fr) minmax(80px, 210px) 150px 140px; align-items: center; gap: 16px; padding: 14px var(--pad); border-top: 1px solid var(--divider); }
  .glyph { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 9px; border: 1px solid var(--stroke); color: var(--dim); }
  .what b, .who b { display: block; font-size: 14px; font-weight: 600; }
  .what { overflow-wrap: break-word; }
  .what small { display: block; margin-top: 2px; color: var(--dim); font-size: 12.5px; }
  .segs { display: flex; gap: 3px; }
  .segs i { flex: 1; height: 5px; border-radius: 3px; background: var(--surface); }
  .segs i.on { background: linear-gradient(90deg, #c9b8ff, #ff9dc4); }
  .bar { display: block; flex: 1; height: 5px; border-radius: 3px; background: var(--surface); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 3px; background: linear-gradient(90deg, #c9b8ff, #ff9dc4); }
  .bar.met i { background: #7fe0b5; }
  .track { display: flex; flex-direction: column; gap: 7px; min-width: 0; }
  .track .bar { flex: none; }
  .track small { color: var(--dim); font-size: 11.5px; }
  .count { white-space: nowrap; text-align: right; font-size: 13.5px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .reward, .paid { justify-self: end; display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; white-space: nowrap; }
  .reward { padding: 5px 11px; border-radius: 999px; border: 1px solid #6b5426; background: #1c160b; color: #f3d9a0; }
  .paid { color: #7fe0b5; }
  .note { padding: 0 var(--pad) 14px; color: var(--dim); font-size: 12.5px; line-height: 1.45; }
  .goals .note:first-of-type { padding-top: 4px; }
  .members { border-bottom: 0; }
  .row { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(120px, 1.2fr) 80px 96px 90px; align-items: center; gap: 16px; padding: 12px var(--pad); border-top: 1px solid var(--divider); }
  .row.labels { color: var(--dim); font-size: 12.5px; padding-top: 10px; padding-bottom: 10px; }
  .row.labels span:nth-child(n+3) { text-align: right; }
  .who { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .who > span { min-width: 0; }
  .who b { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; overflow-wrap: anywhere; }
  .who small { display: block; margin-top: 2px; overflow-wrap: anywhere; }
  em { font-style: normal; font-size: 10.5px; font-weight: 650; padding: 1px 6px; border-radius: 5px; border: 1px solid var(--stroke); color: var(--dim); }
  .hours { display: flex; align-items: center; gap: 12px; }
  .hours b { min-width: 52px; text-align: right; font-size: 13.5px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .num { text-align: right; font-variant-numeric: tabular-nums; font-size: 13.5px; }
  .num.staked { min-width: 0; }
  .num.staked small { display: block; margin-top: 2px; font-size: 12px; }
  .now { justify-self: end; color: var(--dim); font-size: 13px; display: inline-flex; align-items: center; gap: 7px; }
  .now.on::before { content: ''; width: 7px; height: 7px; border-radius: 50%; background: #7fe0b5; }
  .wide { width: calc(100% - 2 * var(--pad)); margin: 18px var(--pad) 0; justify-content: center; }
  .intro { padding: 28px var(--pad) 22px; }
  .intro p { color: var(--dim); font-size: 13.5px; margin-top: 8px; }
  .tools { display: flex; align-items: center; gap: 8px; padding: 14px var(--pad); border-bottom: 1px solid var(--stroke); }
  .tools > button { padding: 6px 11px; border-radius: 7px; font-size: 13px; color: var(--dim); }
  .tools > button.on { background: var(--surface); color: var(--ink); font-weight: 600; }
  .tools small { margin-left: auto; color: var(--dim); font-size: 12.5px; }
  .search { display: flex; flex-direction: row; align-items: center; gap: 8px; width: clamp(160px, 18vw, 240px); padding: 0 10px; min-height: 34px; border: 1px solid var(--stroke); border-radius: 8px; color: var(--dim); }
  .search input { flex: 1; min-width: 0; min-height: 0; padding: 0; border: 0; outline: none; color: var(--ink); font-size: 13px; background: none; }
  .row.list { grid-template-columns: minmax(0, 1fr) 150px 52px 76px 84px 40px 72px; gap: 18px; padding-block: 10px; }
  .row.ranked { grid-template-columns: 36px minmax(0, 1fr) 150px 56px 76px 84px 72px; gap: 18px; padding-block: 10px; }
  :is(.list, .ranked).labels { position: sticky; top: 0; z-index: 1; background: var(--bg, #000); border-top: 0; padding-block: 9px; font-size: 12px; }
  :is(.list, .ranked).labels span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  :is(.list, .ranked).labels span:nth-child(n+2) { text-align: right; }
  .row.list.labels span:first-child { text-align: left; padding-left: 46px; }
  .row.ranked.labels span:nth-child(2) { text-align: left; padding-left: 46px; }
  .row.ranked.labels span:first-child { text-align: center; }
  .rank { text-align: center; font-size: 15px; font-variant-numeric: tabular-nums; color: var(--dim); }
  .num.strong { color: var(--ink); font-weight: 600; }
  .body.board, .find main { align-content: start; }
  .board { overflow-y: auto; }
  .board .intro, .find .intro { padding-block: 22px 18px; border-bottom: 1px solid var(--stroke); }
  .row.yours { background: color-mix(in srgb, #8f7ad6 10%, transparent); }
  em.lock { display: inline-flex; align-items: center; gap: 3px; }
  header .action.on { border-color: var(--ink); }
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
  form, .settings { display: flex; flex-direction: column; gap: 10px; }
  label, .label { display: flex; flex-direction: column; gap: 7px; color: var(--dim); font-size: 12.5px; }
  .emblems { display: flex; flex-wrap: wrap; gap: 6px; max-height: 236px; overflow-y: auto; }
  .search.glyphs { width: 100%; }
  .emblems button { padding: 3px; border-radius: 10px; border: 1.5px solid transparent; }
  .emblems button.on { border-color: var(--ink); }
  .choice { display: flex; align-items: flex-start; gap: 10px; text-align: left; padding: 12px 14px; border: 1px solid var(--stroke); border-radius: 11px; color: var(--dim); }
  .choice.on { border-color: #8f7ad6; background: #120f1d; color: var(--ink); }
  .choice b { display: block; color: var(--ink); font-size: 13.5px; font-weight: 600; }
  .choice small { display: block; margin-top: 3px; font-size: 12.5px; line-height: 1.4; }
  .pair { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .member { display: flex; align-items: center; gap: 10px; }
  .member b { flex: 1; font-size: 13.5px; font-weight: 550; }
  .danger { background: #c9393d; color: white; }
  /* Desktop: Toast centres it on the whole window. Phone: it sits over the page. */
  :global(.phone) .problem { position: absolute; left: 50%; bottom: 18px; transform: translateX(-50%); }
  .problem { margin: 0; display: flex; align-items: center; gap: 8px; padding: 8px 8px 8px 14px; border-radius: 10px; background: var(--panel); border: 1px solid var(--stroke); font-size: 13px; max-width: 90%; }
  /* The page squeezes by the width of its own column (the chat beside it takes room), not the window. */
  @container page (max-width: 760px) { .stats { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  @container page (max-width: 480px) { .stats { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @container page (max-width: 820px) {
    .goal { grid-template-columns: 34px minmax(0, 1fr) auto; grid-template-areas: 'glyph what reward' 'glyph bar count'; row-gap: 10px; }
    .goal > .glyph { grid-area: glyph; align-self: start; }
    .goal > .what { grid-area: what; }
    .goal > .reward, .goal > .paid { grid-area: reward; align-self: start; }
    .goal > .bar, .goal > .track, .goal > .segs { grid-area: bar; }
    .goal > .count { grid-area: count; }
  }
  @container page (max-width: 700px) {
    .members .row { grid-template-columns: minmax(0, 1fr) minmax(120px, 42%); }
    .members .row > :nth-child(3), .members .row > :nth-child(4), .members .row > :nth-child(5) { display: none; }
    .hero { flex-wrap: wrap; }
    h2 { flex-wrap: wrap; }
  }
  @media (max-width: 900px) {
    .body.find, .body.chat { grid-template-columns: minmax(0, 1fr); }
    .start { border-left: 0; border-top: 1px solid var(--stroke); }
    .row { grid-template-columns: minmax(0, 1fr) 90px; }
    .row > :nth-child(3), .row > :nth-child(4), .members .row > :nth-child(5) { display: none; }
    .row.list { grid-template-columns: minmax(0, 1fr) auto; }
    .row.list > :nth-child(n+2):not(.go) { display: none; }
    .hero { flex-wrap: wrap; }
  }
</style>
