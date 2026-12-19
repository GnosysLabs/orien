<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Trophy from '@lucide/svelte/icons/trophy';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Shield from '@lucide/svelte/icons/shield';
  import Swords from '@lucide/svelte/icons/swords';
  import Check from '@lucide/svelte/icons/check';
  import X from '@lucide/svelte/icons/x';
  import Clock from '@lucide/svelte/icons/clock';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Info from '@lucide/svelte/icons/info';
  import Orien from '../pets/Orien.svelte';
  import ClassTag from './ClassTag.svelte';
  import type { Evo, Stage } from '../pets/orien.ts';
  import type { Outfit } from '../pets/outfits.ts';
  import type { ClassKey } from './battle.ts';
  import Ray from '../../components/Ray.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { marketError, marketMessage } from '../pets/copy.ts';
  import { haptic } from '../../platform.ts';
  import type { Label } from '../../labels.ts';

  // The Carnival Arena, on the adventure's glass. The page is the game's three steps, top to bottom:
  // pick a team, challenge a player, earn Rays when the season ends.
  type ArenaOrien = {
    id: number; name: string; seed?: number; stage?: Stage; evo?: Evo;
    outfit?: Outfit | null; class?: ClassKey; battle_level?: number;
  };
  type Row = {
    rank: number; account: number; name: string; rating: number;
    wins: number; losses: number; battles: number; qualified: boolean;
    league: string; reward: number;
    /** Rated battles left against this player today, when the server says. */
    left_today?: number;
  };
  /** The viewer's own standing; `rank` is null outside the listed top, `defence` is the saved team. */
  type Me = Omit<Row, 'rank' | 'name' | 'left_today'> & {
    rank: number | null; name?: string; defence?: number[];
    /** Newer servers: how the saved team did when others challenged it, the last battles, and how last season ended. */
    defence_wins?: number; defence_losses?: number; recent?: Recent[]; last_season?: LastSeason | null;
  };
  /** One battle the viewer was in, from their side. `attacked` is false when someone challenged their team. */
  type Recent = { at: number; opponent: number; opponent_name: string; attacked: boolean; won: boolean; change: number; rating: number | null };
  /** `why` says what keeps a reward waiting, in Orien Network's words. */
  type LastSeason = {
    season: number; rating: number; rank: number; league: string; reward: number; paid: boolean;
    battles?: number; qualified?: boolean; why?: string | null;
  };
  type Board = {
    season: number; qualify: number; leaderboard: Row[];
    season_ends?: number; same_opponent_daily?: number; me?: Me | null;
  };
  type Fight = {
    outcome: 'won' | 'lost'; rating: number; delta: number; league: string; reward: number; old_rating?: number;
    /** Newer servers also say how it went: turns taken, who fought on each side, and rated battles left with this player today. */
    rounds?: number; team?: string[]; opponent_team?: string[]; left_today?: number;
  };
  type Result = {
    won: boolean; name: string; defender: number; before: number; after: number; delta: number; league: string;
    rounds?: number; mine?: string[]; theirs?: string[];
  };

  const START = 1000;
  type League = { name: Label; min: number; reward: number; color: string };
  const SPARK: League = { name: 'Spark', min: 0, reward: 20, color: '#9fb4d8' };
  const LEAGUES: League[] = [
    SPARK,
    { name: 'Flare', min: 1100, reward: 60, color: '#ff9b5c' },
    { name: 'Nova', min: 1300, reward: 150, color: '#b9a6ff' },
    { name: 'Supernova', min: 1500, reward: 300, color: '#ffcf6a' },
    { name: 'Prism', min: 1700, reward: 500, color: '#7ef0d6' },
  ];

  let { call, viewerId, oriens = [], touch = false }: {
    call: (method: 'GET' | 'POST', path: string, body?: unknown) => Promise<any>;
    viewerId?: number | null;
    oriens?: ArenaOrien[];
    /** On a phone: one column, buttons under the thumb. */
    touch?: boolean;
  } = $props();

  let board = $state<Board | null>(null);
  let failed = $state('');
  let refreshing = $state(false);
  let selected = $state<number[]>([]);
  /** The team the server holds, once known: from the board, or saved here. */
  let savedTeam = $state<number[] | null>(null);
  let changedByHand = false;
  let full = $state(false);
  let saving = $state(false);
  /** On a phone a saved team folds into one line, so the players to challenge are a thumb away; Change opens it again. */
  let editing = $state(false);
  let teamTrouble = $state('');
  let fighting = $state<number | null>(null);
  let result = $state<Result | null>(null);
  let trouble = $state('');
  let resultEl = $state<HTMLElement>();
  // A battle that could not start says so at the top of step 2, which may be a screen away from the row tapped.
  let troubleEl = $state<HTMLElement>();
  /** Rated battles left today per player, as the last fight with them said; the ranking's own figure wins when it has one. */
  const utcDay = (secs: number) => Math.floor(secs / 86400);
  let leftAfter = $state<Record<number, number>>({});
  let leftDay = utcDay(Math.floor(Date.now() / 1000));
  let now = $state(Math.floor(Date.now() / 1000));
  let loadId = 0;

  const { t, tr, format, join, settings } = display();
  /** What went wrong, in the person's language: Orien Network's own sentence when it sent one, else `fallback`. */
  const say = (e: unknown, fallback: string) => marketError(e, t, format, fallback);
  const fmt = (n: number) => n.toLocaleString(settings.language);
  /** "Nova, Pip and Juno": English as Britain writes it, every other language its own way. */
  const listed = (items: string[]) =>
    new Intl.ListFormat(settings.language === 'en' ? 'en-GB' : settings.language, { style: 'long', type: 'conjunction' }).format(items);
  /** "Nova, Pip and Juno beat Sol and Bramble in 14 turns", with as much of it as the server told. */
  function story(r: Result) {
    if (r.mine?.length && r.theirs?.length) {
      const [winners, losers] = r.won ? [r.mine, r.theirs] : [r.theirs, r.mine];
      if (!r.rounds) return format('{0} beat {1}.', listed(winners), listed(losers));
      return r.rounds === 1 ? format('{0} beat {1} in 1 turn.', listed(winners), listed(losers))
        : format('{0} beat {1} in {2} turns.', listed(winners), listed(losers), r.rounds);
    }
    if (!r.rounds) return '';
    return r.rounds === 1 ? t('The battle took 1 turn.') : format('The battle took {0} turns.', r.rounds);
  }
  const record = (wins: number, losses: number) => wins === 1
    ? losses === 1 ? t('1 win · 1 loss') : format('1 win · {0} losses', losses)
    : losses === 1 ? format('{0} wins · 1 loss', wins) : format('{0} wins · {1} losses', wins, losses);
  const rangeOf = (lg: League) => lg.min === 0 ? format('Under {0}', LEAGUES[1]!.min)
    : lg.name === 'Prism' ? format('{0} and up, top 10', lg.min) : format('{0} and up', lg.min);
  const sameTeam = (a: number[], b: number[]) => a.length === b.length && a.every(id => b.includes(id));
  const leagueOf = (rating: number) => [...LEAGUES].reverse().find(l => rating >= l.min) ?? SPARK;
  const leagueColor = (name: string) => LEAGUES.find(l => l.name === name)?.color ?? SPARK.color;

  const myId = $derived(board?.me?.account ?? viewerId ?? null);
  const me = $derived.by<Me | null>(() => {
    if (!board) return null;
    if (board.me) return board.me;
    return board.leaderboard.find(r => r.account === myId) ?? null;
  });
  /** In the season ranking: a saved team, or a battle fought. */
  const joined = $derived(savedTeam != null || (!!me && (me.rank != null || me.battles > 0 || !!me.defence?.length)));
  const rating = $derived(me?.rating ?? START);
  const league = $derived(LEAGUES.find(l => l.name === me?.league) ?? leagueOf(rating));
  const next = $derived(LEAGUES.find(l => l.min > rating));
  const qualify = $derived(board?.qualify ?? 10);
  const battles = $derived(me?.battles ?? 0);
  const toGo = $derived(Math.max(0, qualify - battles));
  const reward = $derived(me?.reward ?? league.reward);
  const daily = $derived(board?.same_opponent_daily ?? 3);
  const daysLeft = $derived.by(() => {
    if (!board) return 0;
    const ends = board.season_ends ?? (board.season + 1) * 28 * 86400;
    return Math.max(0, Math.ceil((ends - now) / 86400));
  });
  const others = $derived(board ? board.leaderboard.filter(r => r.account !== myId).length : 0);
  const teamState = $derived(!selected.length ? 'empty' : savedTeam && sameTeam(selected, savedTeam) ? 'saved' : savedTeam ? 'changed' : 'new');
  /** A phone that has been here before: the three steps shrink to their names, the saved team to one line. */
  const brief = $derived(touch && joined && battles > 0);
  const folded = $derived(touch && teamState === 'saved' && !editing && !teamTrouble);
  const lineup = $derived(selected.map(id => oriens.find(o => o.id === id)).filter((o): o is ArenaOrien => !!o));

  async function load() {
    const id = ++loadId;
    refreshing = true;
    try {
      const fresh = await call('GET', '/battle/arena') as Board;
      if (id !== loadId) return;
      board = fresh;
      failed = '';
      now = Math.floor(Date.now() / 1000);
      const today = utcDay(now);
      if (today !== leftDay) { leftDay = today; leftAfter = {}; }
      const held = fresh.me?.defence?.filter(id => oriens.some(o => o.id === id));
      if (held?.length) {
        savedTeam = held;
        if (!changedByHand) selected = [...held];
      } else if (!changedByHand && !selected.length) {
        // No saved team yet: offer the first three, one tap from saved.
        selected = oriens.slice(0, 3).map(o => o.id);
      }
    } catch (e) {
      if (id !== loadId) return;
      const text = say(e, t('The Arena could not be loaded.'));
      if (board) trouble = text; else failed = text;
    } finally { if (id === loadId) refreshing = false; }
  }

  onMount(() => {
    void load();
    // Back from the background (a phone most of all): ratings and battles left may have moved.
    const wake = () => { if (!document.hidden && !refreshing && !saving && fighting == null) void load(); };
    document.addEventListener('visibilitychange', wake);
    return () => document.removeEventListener('visibilitychange', wake);
  });
  /** The phone's back gesture: puts a battle's result away first, then the team editor. False when there is none. */
  export function back() {
    if (result) { result = null; return true; }
    if (editing) { editing = false; return true; }
    return false;
  }

  function toggle(id: number) {
    teamTrouble = '';
    if (selected.includes(id)) { selected = selected.filter(x => x !== id); full = false; }
    else if (selected.length < 3) { selected = [...selected, id]; full = false; }
    else { full = true; haptic('warning'); return; }
    haptic('select');
    changedByHand = true;
  }

  async function saveTeam() {
    if (!selected.length || saving) return;
    saving = true;
    teamTrouble = '';
    full = false;
    try {
      const team = [...selected];
      await call('POST', '/battle/arena/defence', { oriens: team });
      savedTeam = team;
      editing = false;
      await load();
    } catch (e) {
      teamTrouble = say(e, t('Your team could not be saved. Try again.'));
    } finally { saving = false; }
  }

  async function fight(defender: number, name: string) {
    if (fighting != null) return;
    fighting = defender;
    trouble = '';
    result = null;
    const before = rating;
    try {
      const res = await call('POST', '/battle/arena/fight', { defender }) as Fight;
      result = {
        won: res.outcome === 'won', name, defender, league: res.league,
        before: res.old_rating ?? before, after: res.rating, delta: res.delta,
        rounds: res.rounds, mine: res.team, theirs: res.opponent_team,
      };
      if (res.left_today != null) {
        const today = utcDay(Math.floor(Date.now() / 1000));
        if (today !== leftDay) { leftDay = today; leftAfter = {}; }
        leftAfter = { ...leftAfter, [defender]: res.left_today };
      }
      haptic(res.outcome === 'won' ? 'success' : 'warning');
      await load();
    } catch (e) {
      trouble = say(e, t('The battle could not start. Try again.'));
      haptic('error');
    } finally { fighting = null; }
    await tick();
    (resultEl ?? troubleEl)?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  }

  /** When the season ends, as the end of a sentence: today, tomorrow, in 26 days. */
  const ends = $derived(daysLeft === 0 ? t('today') : daysLeft === 1 ? t('tomorrow') : format('in {0} days', daysLeft));
  const activeLeftAfter = () => utcDay(now) === leftDay ? leftAfter : {};
  const leftOf = (row: Row) => row.left_today ?? activeLeftAfter()[row.account];
  const leftWith = (account: number) => board?.leaderboard.find(r => r.account === account)?.left_today ?? activeLeftAfter()[account];

  const last = $derived(me?.last_season ?? null);
  const recent = $derived(me?.recent ?? []);
  const defended = $derived((me?.defence_wins ?? 0) + (me?.defence_losses ?? 0));
  /** How last season ended, as one sentence. */
  const lastLine = $derived.by(() => {
    if (!last) return '';
    if (last.reward > 0) return last.paid
      ? format('Last season you finished #{0} in {1} league and got {2} Rays.', last.rank, tr(last.league), last.reward)
      : format('Last season you finished #{0} in {1} league. Your {2} Rays are waiting.', last.rank, tr(last.league), last.reward);
    if (last.battles != null && last.qualified === false) return format('Last season you fought {0} of {1} battles, so there was no reward.', last.battles, qualify);
    return format('Last season you finished #{0} in {1} league.', last.rank, tr(last.league));
  });
  /** A recent battle in a few words, from the viewer's side. */
  const told = (r: Recent) => {
    const name = r.opponent_name || t('Someone');
    return r.attacked ? (r.won ? format('You beat {0}', name) : format('You lost to {0}', name))
      : (r.won ? format('Your team held off {0}', name) : format('{0} beat your team', name));
  };
  /** "3 hours ago", in the person's language. */
  const ago = (at: number) => {
    const past = Math.max(0, now - at);
    const say = new Intl.RelativeTimeFormat(settings.language, { numeric: 'auto', style: 'short' });
    return past < 3600 ? say.format(-Math.max(1, Math.round(past / 60)), 'minute')
      : past < 86400 ? say.format(-Math.round(past / 3600), 'hour') : say.format(-Math.round(past / 86400), 'day');
  };
</script>

<div class="arena" class:touch>
  {#if !board}
    <div class="state" role="status">
      {#if failed}
        <p>{failed}</p>
        <button class="ghost" onclick={load}><RefreshCw size={14}/>{t('Try again')}</button>
      {:else}
        <p>{t('Loading the Arena…')}</p>
      {/if}
    </div>
  {:else}
    <div class="flow">
      <!-- How it works: the whole game in three lines, ticked off as you go. -->
      <section class="how" class:brief aria-label={t('How the Arena works')}>
        <h3>{t('How the Arena works')}</h3>
        <ol>
          <li class:done={joined}>
            <span class="num" aria-hidden="true">{#if joined}<Check size={14}/>{:else}1{/if}</span>
            <span class="txt"><b>{t('Pick your team')}</b><span>{t('Choose up to 3 Oriens. They attack and defend for you.')}</span></span>
          </li>
          <li class:done={battles > 0}>
            <span class="num" aria-hidden="true">{#if battles > 0}<Check size={14}/>{:else}2{/if}</span>
            <span class="txt"><b>{t('Challenge players')}</b><span>{t('The battle plays out by itself, right away. Win to raise your rating.')}</span></span>
          </li>
          <li class:done={toGo === 0}>
            <span class="num" aria-hidden="true">{#if toGo === 0}<Check size={14}/>{:else}3{/if}</span>
            <span class="txt"><b>{t('Earn Rays each season')}</b><span>{format('Fight {0} battles in a 4-week season to get Rays for your league.', qualify)}</span></span>
          </li>
        </ol>
      </section>

      {#if last}
        <!-- How last season ended, and a reward still waiting to be paid. -->
        <section class="last" class:waiting={last.reward > 0 && !last.paid} style:--lc={leagueColor(last.league)} aria-label={t('Last season')}>
          <span class="badge" aria-hidden="true"><Trophy size={18}/></span>
          <p>
            <b>{lastLine}</b>
            {#if last.reward > 0 && !last.paid}
              <span>{last.why ? marketMessage(last.why, t, format) : t('They are on their way.')}</span>
            {/if}
          </p>
        </section>
      {/if}

      <!-- Your season: where you stand, and what is left to do. -->
      <section class="panel season" style:--lc={league.color} aria-label={t('Your season')}>
        <div class="standing">
          <span class="league"><i></i>{format('{0} league', t(league.name))}</span>
          <strong>{fmt(rating)}</strong>
          <span class="sub">
            {#if !joined}{t('Starting rating')}{:else if me?.rank != null}{format('Rating · Rank #{0}', me.rank)}{:else}{t('Rating')}{/if}
          </span>
        </div>
        {#if joined}
          <dl class="facts">
            <div><dt>{t('Record')}</dt><dd>{record(me?.wins ?? 0, me?.losses ?? 0)}</dd></div>
            {#if defended > 0}
              <div><dt>{t('When challenged')}</dt><dd>{record(me?.defence_wins ?? 0, me?.defence_losses ?? 0)}</dd></div>
            {/if}
            <div>
              <dt>{t('Next league')}</dt>
              <dd>{#if !next}{t('You are in the top league')}
                {:else if next.name === 'Prism'}{format('{0} more rating for {1} (top 10 only)', next.min - rating, t(next.name))}
                {:else}{format('{0} more rating for {1}', next.min - rating, t(next.name))}{/if}</dd>
            </div>
            <div><dt>{t('Season ends')}</dt><dd><Clock size={14}/>{ends}</dd></div>
          </dl>
        {:else}
          <p class="welcome">
            <b>{t('You are not in the ranking yet.')}</b>
            {daysLeft === 0 ? format('Save your team in step 1 to join. Everyone starts at {0} rating, and this season ends today.', START)
              : daysLeft === 1 ? format('Save your team in step 1 to join. Everyone starts at {0} rating, and this season ends tomorrow.', START)
              : format('Save your team in step 1 to join. Everyone starts at {0} rating, and this season ends in {1} days.', START, daysLeft)}
          </p>
        {/if}
        <div class="qualify">
          <div class="qhead"><b>{t('Battles this season')}</b><span>{battles} / {qualify}</span></div>
          <div class="bar" role="progressbar" aria-valuemin={0} aria-valuemax={qualify} aria-valuenow={Math.min(battles, qualify)}>
            <i style:width="{Math.min(100, battles / qualify * 100)}%"></i>
          </div>
          <p>
            {#if toGo === 0}
              {t('Your league reward right now:')} <span class="rays"><Ray size={14}/>{format('{0} Rays', reward)}</span>
            {:else}
              {toGo === 1 ? t('Fight 1 more battle to earn your league’s reward') : format('Fight {0} more battles to earn your league’s reward', toGo)}
            {/if}
          </p>
        </div>
      </section>

      <div class="cols">
        <!-- Step 1: the team. -->
        <section class="panel step team" aria-labelledby="arena-team">
          <header>
            <span class="num" aria-hidden="true">1</span>
            <div class="head">
              <h3 id="arena-team">{t('Your team')}</h3>
              <p>{t('This team attacks and defends for you. Tap an Orien to add it or take it out.')}</p>
            </div>
            {#if oriens.length}<span class="count" aria-label={format('{0} of {1} picked', selected.length, 3)}>{format('{0} of {1}', selected.length, 3)}</span>{/if}
          </header>
          {#if oriens.length && folded}
            <div class="lineup">
              <span class="faces" aria-hidden="true">
                {#each lineup as o (o.id)}
                  {#if o.seed != null}<Orien seed={o.seed} stage={o.stage ?? 'Regular'} evo={o.evo ?? 0} outfit={o.outfit} size={40} portrait/>{/if}
                {/each}
              </span>
              <span class="names"><b>{listed(lineup.map(o => o.name))}</b><small>{t('This team is fighting for you now.')}</small></span>
              <button class="ghost" onclick={() => editing = true}>{t('Change')}</button>
            </div>
          {:else if oriens.length}
            <div class="roster">
              {#each oriens as o (o.id)}
                {@const on = selected.includes(o.id)}
                <button type="button" class="unit" class:on onclick={() => toggle(o.id)} aria-pressed={on}>
                  <span class="tick" aria-hidden="true">{#if on}<Check size={13}/>{/if}</span>
                  {#if o.seed != null}
                    <Orien seed={o.seed} stage={o.stage ?? 'Regular'} evo={o.evo ?? 0} outfit={o.outfit} size={62} portrait/>
                  {/if}
                  <b>{o.name}</b>
                  <span class="tags">
                    {#if o.class}<ClassTag of={o.class} size={12}/>{/if}
                    {#if o.battle_level}<span>{format('Lv. {0}', o.battle_level)}</span>{/if}
                  </span>
                </button>
              {/each}
            </div>
            <div class="foot">
              <p class="reason" class:warn={!!teamTrouble || full} role="status">
                {#if teamTrouble}{teamTrouble}
                {:else if full}{t('Your team is full. Take one out to add another.')}
                {:else if teamState === 'empty'}{t('Pick at least one Orien.')}
                {:else if teamState === 'saved'}{t('This team is fighting for you now.')}
                {:else if teamState === 'changed'}{t('You changed your team. Save it to use it.')}
                {:else if joined}{t('Save to set who fights for you.')}
                {:else}{format('Save your team to join the ranking at {0} rating.', START)}{/if}
              </p>
              <button class="go" class:done={teamState === 'saved' && !saving} disabled={saving || teamState === 'empty' || teamState === 'saved'} onclick={saveTeam}>
                {#if saving}{t('Saving…')}
                {:else if teamState === 'saved'}<Check size={15}/>{t('Team saved')}
                {:else}<Shield size={15}/>{teamState === 'changed' ? t('Update team') : t('Save team')}{/if}
              </button>
            </div>
          {:else}
            <p class="lonely">{t('You need an Orien to play. Adopt one in the Orienverse first, then come back.')}</p>
          {/if}
        </section>

        <!-- Step 2: pick someone and battle. -->
        <section class="panel step challenge" aria-labelledby="arena-challenge">
          <header>
            <span class="num" aria-hidden="true">2</span>
            <div class="head">
              <h3 id="arena-challenge">{t('Challenge a player')}</h3>
              <p>{format('The battle plays out by itself, right away: your team against theirs, in calm weather with no class bonus. You can battle the same player for rating {0} times a day.', daily)}</p>
            </div>
            <button class="ghost" disabled={refreshing} onclick={load} title={t('Refresh the ranking')}><RefreshCw size={14}/>{t('Refresh')}</button>
          </header>

          {#if result}
            {@const left = leftWith(result.defender)}
            <div class="result" class:won={result.won} role="status" bind:this={resultEl}>
              <span class="badge" aria-hidden="true">{#if result.won}<Trophy size={22}/>{:else}<Shield size={22}/>{/if}</span>
              <div class="what">
                <b>{result.won ? format('You won against {0}!', result.name) : format('You lost to {0}.', result.name)}</b>
                <p class="change">
                  <span>{t('Rating')}</span>
                  <span class="was">{fmt(result.before)}</span>
                  <ArrowRight size={15}/>
                  <strong>{fmt(result.after)}</strong>
                  <em class:up={result.delta > 0} class:down={result.delta < 0}>{result.delta > 0 ? '+' : ''}{result.delta}</em>
                </p>
                {#if story(result)}<p class="story">{story(result)}</p>{/if}
                <p class="after">
                  {join(format('{0} league.', tr(result.league)),
                    result.won ? t('Keep going to climb the ranking.') : t('Try a different team, or pick a player with a lower rating.'))}
                </p>
              </div>
              <div class="choices">
                <button class="go small" disabled={fighting != null || left === 0} onclick={() => fight(result!.defender, result!.name)}>
                  <Swords size={14}/>{fighting === result.defender ? t('Battling…') : t('Battle again')}
                </button>
                <button class="ghost" onclick={() => result = null}>{t('Close')}</button>
                {#if left === 0}<small>{format('No rated battles left with {0} today.', result.name)}</small>{/if}
              </div>
            </div>
          {/if}
          {#if trouble}
            <div class="trouble" role="alert" bind:this={troubleEl}>
              <Info size={18}/>
              <p>{trouble}</p>
              <button class="icon" aria-label={t('Dismiss')} onclick={() => trouble = ''}><X size={16}/></button>
            </div>
          {/if}

          {#if !oriens.length}
            <p class="tip"><Info size={15}/>{t('You need an Orien before you can battle.')}</p>
          {:else if !joined && others > 0}
            <p class="tip"><Info size={15}/>{t('Save your team first, so you choose who fights. Without one, your first three Oriens go in.')}</p>
          {/if}

          {#if board.leaderboard.length}
            <ol class="ranking">
              {#each board.leaderboard as row (row.account)}
                {@const mine = row.account === myId}
                {@const left = leftOf(row)}
                <li class:me={mine} style:--lc={leagueColor(row.league)}>
                  <span class="rank" class:top={row.rank <= 3} aria-label={format('Rank {0}', row.rank)}>{row.rank}</span>
                  <span class="who">
                    <b>{row.name}{#if mine}<span class="you">{t('You')}</span>{/if}</b>
                    <small>
                      <span class="lg"><i></i>{tr(row.league)}</span>
                      <span class="inline-score">{format('{0} rating', row.rating)}</span>
                      <span class="record">{record(row.wins, row.losses)}</span>
                    </small>
                  </span>
                  <span class="score"><strong>{fmt(row.rating)}</strong><small>{t('rating')}</small></span>
                  {#if !mine}
                    <span class="act">
                      <button class="go small" disabled={fighting != null || !oriens.length || left === 0} onclick={() => fight(row.account, row.name)}>
                        <Swords size={14}/>{fighting === row.account ? t('Battling…') : t('Challenge')}
                      </button>
                      {#if left != null}
                        <small class:none={left === 0}>{left === 0 ? t('None left today') : format('{0} of {1} left today', left, daily)}</small>
                      {/if}
                    </span>
                  {/if}
                </li>
              {/each}
            </ol>
            {#if others === 0}
              <p class="quiet">{t('You are the only one here so far. Others can challenge you as soon as they join.')}</p>
            {/if}
          {:else}
            <div class="nobody">
              <span class="badge" aria-hidden="true"><Trophy size={24}/></span>
              <b>{t('No one is in the ranking yet')}</b>
              <p>{t('Save your team and you will be the first. Others can challenge you as soon as they join.')}</p>
            </div>
          {/if}
        </section>

        <!-- Step 3: what the season pays. -->
        <section class="panel step rewards" aria-labelledby="arena-rewards">
          <header>
            <span class="num" aria-hidden="true">3</span>
            <div class="head">
              <h3 id="arena-rewards">{t('Season rewards')}</h3>
              <p>{format('When the 4-week season ends, everyone with {0} or more battles gets Rays for the league they are in. The higher your rating, the better the league.', qualify)}</p>
            </div>
          </header>
          <ol class="track">
            {#each LEAGUES as lg (lg.name)}
              {@const here = lg.name === league.name}
              <li class:here style:--lc={lg.color}>
                <span class="mark">{#if here}{joined ? t('You are here') : t('You start here')}{/if}</span>
                <b>{t(lg.name)}</b>
                <small>{rangeOf(lg)}</small>
                <span class="prize"><Ray size={14}/>{format('{0} Rays', lg.reward)}</span>
              </li>
            {/each}
          </ol>
          <p class="tip"><Info size={15}/>{t('Rays are paid when the season ends, under the same rules as adventure Rays: a verified wallet that mined for 3 hours that day. If you are not ready then, your Rays wait for you.')}</p>
        </section>

        {#if joined}
          <!-- What happened lately, also while you were away. -->
          <section class="panel step lately" aria-labelledby="arena-lately">
            <header>
              <span class="num plain" aria-hidden="true"><Clock size={14}/></span>
              <div class="head">
                <h3 id="arena-lately">{t('Recent battles')}</h3>
                <p>{t('Other players can challenge your team at any time. Those battles change your rating too.')}</p>
              </div>
            </header>
            {#if recent.length}
              <ul class="log">
                {#each recent as r, i (r.at + ':' + r.opponent + ':' + r.attacked + ':' + i)}
                  <li class:won={r.won}>
                    <span class="side" aria-hidden="true">{#if r.attacked}<Swords size={15}/>{:else}<Shield size={15}/>{/if}</span>
                    <span class="said"><b>{told(r)}</b><small>{ago(r.at)}</small></span>
                    <em class:up={r.change > 0} class:down={r.change < 0}>{r.change > 0 ? '+' : ''}{r.change}</em>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="quiet">{t('No battles yet this season.')}</p>
            {/if}
          </section>
        {/if}
      </div>

    </div>
  {/if}
</div>

<style>
  /* Everything sits on the adventure's glass. Groups are soft tinted panes in the arena's gold, never grey fills;
     words that matter are in ink, sized to read. */
  .arena { --gold: #ffcf6a; --lilac: #b9a6ff; --mint: #7ef0d6; --warm: #ffb35c;
    --soft: color-mix(in srgb, var(--ink) 80%, transparent);
    /* Outlines of things you can press or read as a shape: stronger than the app's hairline, which fades on the glass. */
    --line: color-mix(in srgb, var(--ink) 26%, transparent);
    container: arena / inline-size; padding: 16px var(--gutter, 22px) 30px; color: var(--ink); font-size: 13.5px; line-height: 1.45; }
  .flow { display: grid; gap: 14px; }
  h3 { margin: 0; font-size: 16px; line-height: 1.25; font-weight: 680; letter-spacing: -.018em; }
  p { margin: 0; }

  .state { display: grid; place-content: center; justify-items: center; gap: 12px; min-height: 260px; text-align: center; font-size: 14px; }

  .num { flex: none; width: 26px; height: 26px; border-radius: 50%; display: grid; place-items: center;
    font-size: 13.5px; font-weight: 740; font-variant-numeric: tabular-nums; background: var(--gold); color: #2a1d00; }

  /* ---- How it works ---- */
  .how { display: grid; gap: 9px; }
  .how h3 { font-size: 13px; font-weight: 650; letter-spacing: 0; color: var(--soft); }
  .how ol { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; }
  /* (justify-content, text-align: the phone app's own page centres anything called .done.) */
  .how li { display: flex; align-items: flex-start; justify-content: flex-start; gap: 11px; padding: 12px 14px; border-radius: 14px; text-align: start;
    border: 1px solid color-mix(in srgb, var(--gold) 28%, var(--stroke)); background: color-mix(in srgb, var(--gold) 6%, transparent); }
  .how li.done .num { background: var(--mint); color: #063b30; }
  .txt { display: grid; gap: 2px; min-width: 0; }
  .txt b { font-size: 14px; font-weight: 680; }
  .txt span { font-size: 13px; color: var(--soft); }

  /* ---- Panels ---- */
  .panel { border-radius: 16px; padding: 16px 18px; border: 1px solid color-mix(in srgb, var(--gold) 30%, var(--stroke));
    background: color-mix(in srgb, var(--gold) 7%, transparent); }
  .step { display: grid; gap: 14px; align-content: start; }
  /* A step's head: its number, its name, one thing to its right, and a sentence of help under the name. */
  /* (height, margin, position: the phone app's own page gives every <header> a fixed height and negative side margins.) */
  .step > header { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; grid-template-rows: minmax(36px, auto) auto; align-items: center; gap: 2px 12px;
    position: static; height: auto; margin: 0; justify-content: normal; }
  .head { display: contents; }
  .head h3 { grid-column: 2; }
  .head p { grid-column: 2 / -1; grid-row: 2; font-size: 13px; color: var(--soft); max-width: 68ch; }
  .step > header > .count, .step > header > .ghost { grid-column: 3; grid-row: 1; }
  .count { flex: none; font-size: 13px; font-weight: 700; font-variant-numeric: tabular-nums; padding: 3px 10px; border-radius: 999px;
    border: 1px solid color-mix(in srgb, var(--gold) 55%, var(--stroke)); white-space: nowrap; }

  /* ---- Your season ---- */
  .season { display: grid; grid-template-columns: auto minmax(0, 1fr) minmax(240px, 1.05fr); align-items: center; gap: 14px 28px;
    border-color: color-mix(in srgb, var(--lc) 45%, var(--stroke)); background: color-mix(in srgb, var(--lc) 9%, transparent);
    box-shadow: inset 4px 0 0 var(--lc); padding-left: 22px; }
  .standing { display: grid; gap: 1px; }
  .league { display: inline-flex; align-items: center; gap: 7px; font-size: 13px; font-weight: 700; color: color-mix(in srgb, var(--lc) 55%, var(--ink)); }
  .league i, .lg i { width: 9px; height: 9px; border-radius: 50%; background: var(--lc); flex: none; }
  .standing strong { font-size: 40px; line-height: 1.05; font-weight: 760; letter-spacing: -.03em; font-variant-numeric: tabular-nums; }
  .sub { font-size: 13px; color: var(--soft); }
  .facts { display: grid; gap: 7px; margin: 0; }
  .facts > div { display: grid; grid-template-columns: 124px minmax(0, 1fr); align-items: baseline; column-gap: 12px; }
  .facts dt { font-size: 13px; color: var(--soft); }
  .facts dd { margin: 0; display: inline-flex; align-items: center; gap: 5px; font-size: 13.5px; font-weight: 640; }
  .welcome { font-size: 13.5px; color: var(--soft); max-width: 52ch; padding: 0; text-align: start; }
  .welcome b { display: block; font-size: 14.5px; font-weight: 680; color: var(--ink); margin-bottom: 2px; }
  .qualify { display: grid; gap: 7px; }
  .qhead { display: flex; align-items: baseline; justify-content: space-between; gap: 10px; font-size: 13.5px; }
  .qhead b { font-weight: 660; }
  .qhead span { font-weight: 720; font-variant-numeric: tabular-nums; }
  .bar { height: 10px; border-radius: 99px; background: color-mix(in srgb, var(--ink) 13%, transparent); overflow: hidden; }
  .bar i { display: block; height: 100%; min-width: 0; border-radius: 99px; background: linear-gradient(90deg, #ffe09a, #ffb35c); }
  .qualify p { font-size: 13px; color: var(--soft); }
  .rays { display: inline-flex; align-items: center; gap: 4px; font-weight: 680; color: var(--ink); white-space: nowrap; vertical-align: bottom; }

  /* ---- Step 1: team ---- */
  /* Wide: the team and the rewards on the left, the players to challenge down the right. Narrow: 1, 2, 3 in a column. */
  .cols { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.3fr); grid-template-rows: auto 1fr; gap: 14px; align-items: start;
    grid-template-areas: "team challenge" "rewards challenge" "lately challenge"; }
  .lately { grid-area: lately; }
  .team { grid-area: team; }
  .challenge { grid-area: challenge; }
  .rewards { grid-area: rewards; container: rewards / inline-size; }
  .roster { display: grid; grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 10px; }
  .unit { position: relative; display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 12px 8px 10px; border-radius: 14px;
    border: 1.5px solid var(--line); background: none; color: var(--ink); cursor: pointer; transition: border-color .15s, background .15s; }
  .unit:hover { border-color: color-mix(in srgb, var(--gold) 60%, var(--stroke)); }
  .unit.on { border-color: var(--gold); background: color-mix(in srgb, var(--gold) 18%, transparent); box-shadow: inset 0 0 0 1px var(--gold); }
  .tick { position: absolute; top: 7px; right: 7px; width: 20px; height: 20px; border-radius: 50%; display: grid; place-items: center;
    border: 1.5px solid var(--line); color: #2a1d00; }
  .unit.on .tick { background: var(--gold); border-color: var(--gold); }
  .unit b { max-width: 100%; font-size: 13.5px; font-weight: 660; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tags { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 2px 6px; min-height: 16px; font-size: 12.5px; color: var(--soft); }
  .foot { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 10px 14px;
    padding-top: 13px; border-top: 1px solid color-mix(in srgb, var(--gold) 24%, var(--stroke)); }
  .reason { flex: 1; min-width: 180px; font-size: 13px; color: var(--soft); }
  .reason.warn { color: color-mix(in srgb, var(--warm) 62%, var(--ink)); font-weight: 600; }
  .lonely { font-size: 13.5px; }

  /* ---- Buttons ---- */
  .go { display: inline-flex; align-items: center; justify-content: center; gap: 7px; min-height: 40px; padding: 0 17px; border-radius: 11px;
    font-size: 13.5px; font-weight: 700; white-space: nowrap; background: var(--gold); color: #2a1d00;
    border: 1px solid color-mix(in srgb, #2a1d00 20%, var(--gold)); cursor: pointer; }
  .go:enabled:hover { background: #ffdc8f; }
  .go:disabled { opacity: .5; }
  .go.done, .go.done:disabled { opacity: 1; background: color-mix(in srgb, var(--mint) 20%, transparent); color: var(--ink);
    border-color: color-mix(in srgb, var(--mint) 60%, var(--stroke)); }
  .go.small { min-height: 36px; padding: 0 13px; font-size: 13px; }
  .ghost { flex: none; display: inline-flex; align-items: center; justify-content: center; gap: 6px; min-height: 36px; padding: 0 12px; border-radius: 10px;
    font-size: 13px; font-weight: 620; color: var(--ink); background: none; border: 1px solid var(--line); white-space: nowrap; cursor: pointer; }
  .ghost:enabled:hover { border-color: color-mix(in srgb, var(--gold) 60%, var(--stroke)); background: color-mix(in srgb, var(--gold) 10%, transparent); }

  /* ---- Step 2: result, trouble, ranking ---- */
  .result { display: flex; flex-wrap: wrap; align-items: center; gap: 12px 16px; padding: 14px 16px; border-radius: 14px;
    border: 1.5px solid color-mix(in srgb, var(--lilac) 60%, var(--stroke)); background: color-mix(in srgb, var(--lilac) 14%, transparent); }
  .result.won { border-color: color-mix(in srgb, var(--mint) 65%, var(--stroke)); background: color-mix(in srgb, var(--mint) 14%, transparent); }
  .badge { flex: none; width: 46px; height: 46px; border-radius: 14px; display: grid; place-items: center; color: #2c2350;
    background: linear-gradient(150deg, #ece6ff, #b9a6ff); }
  .result.won .badge { color: #063b30; background: linear-gradient(150deg, #d9fff5, #7ef0d6); }
  .what { flex: 1; min-width: 200px; display: grid; gap: 4px; }
  .what > b { font-size: 16px; font-weight: 700; letter-spacing: -.015em; }
  .change { display: flex; flex-wrap: wrap; align-items: center; gap: 7px; font-size: 14px; font-variant-numeric: tabular-nums; }
  .change .was { color: var(--soft); }
  .change strong { font-size: 18px; font-weight: 760; }
  .change em { font-style: normal; font-weight: 720; padding: 1px 8px; border-radius: 999px; border: 1px solid var(--line); }
  .change em.up { color: color-mix(in srgb, #2fbf9b 70%, var(--ink)); border-color: color-mix(in srgb, var(--mint) 60%, var(--stroke)); }
  .change em.down { color: color-mix(in srgb, #ff7d6e 70%, var(--ink)); border-color: color-mix(in srgb, #ff7d6e 50%, var(--stroke)); }
  .story { font-size: 13.5px; }
  .after { font-size: 13px; color: var(--soft); }
  .choices { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .choices small { flex-basis: 100%; font-size: 12.5px; color: var(--soft); }
  .trouble { display: flex; align-items: flex-start; gap: 10px; padding: 12px 12px 12px 14px; border-radius: 14px; font-size: 13.5px; font-weight: 560;
    border: 1.5px solid color-mix(in srgb, var(--warm) 65%, var(--stroke)); background: color-mix(in srgb, var(--warm) 14%, transparent); }
  .trouble > :global(svg) { flex: none; margin-top: 1px; color: color-mix(in srgb, var(--warm) 70%, var(--ink)); }
  .trouble p { flex: 1; min-width: 0; }
  .trouble .icon { flex: none; margin: -4px -2px -4px 0; color: var(--ink); }
  .tip { display: flex; align-items: flex-start; gap: 8px; font-size: 13px; color: var(--soft); }
  .tip :global(svg) { flex: none; margin-top: 2px; color: color-mix(in srgb, var(--gold) 65%, var(--ink)); }

  .ranking { list-style: none; margin: 0; padding: 0; }
  .ranking li { display: flex; align-items: center; gap: 12px; padding: 11px 6px; border-top: 1px solid color-mix(in srgb, var(--gold) 22%, var(--stroke)); }
  .ranking li.me { margin: 0 -8px; padding: 11px 14px; border-radius: 12px; border: 1px solid color-mix(in srgb, var(--lc) 55%, var(--stroke));
    background: color-mix(in srgb, var(--lc) 12%, transparent); }
  .ranking li.me + li { border-top-color: transparent; }
  .rank { flex: none; width: 30px; height: 30px; border-radius: 50%; display: grid; place-items: center; font-size: 13.5px; font-weight: 740;
    font-variant-numeric: tabular-nums; border: 1.5px solid var(--line); }
  .rank.top { background: var(--gold); border-color: var(--gold); color: #2a1d00; }
  .who { flex: 1; min-width: 0; display: grid; gap: 2px; }
  .who b { display: flex; align-items: center; gap: 7px; font-size: 14px; font-weight: 660; overflow-wrap: anywhere; }
  .you { flex: none; font-size: 12px; font-weight: 720; padding: 1px 8px; border-radius: 999px; background: var(--gold); color: #2a1d00; }
  .who small { display: flex; flex-wrap: wrap; align-items: center; gap: 1px 5px; font-size: 12.5px; color: var(--soft); }
  .who small > span + span::before { content: '·'; margin-right: 5px; font-weight: 400; color: var(--soft); }
  .lg { display: inline-flex; align-items: center; gap: 6px; }
  .inline-score { display: none; font-weight: 700; color: var(--ink); font-variant-numeric: tabular-nums; }
  .score { flex: none; display: grid; justify-items: end; line-height: 1.15; }
  .score strong { font-size: 17px; font-weight: 760; font-variant-numeric: tabular-nums; }
  .score small { font-size: 12px; color: var(--soft); }
  .act { flex: none; display: grid; justify-items: end; gap: 3px; }
  .act small { font-size: 12px; color: var(--soft); white-space: nowrap; }
  .act small.none { color: color-mix(in srgb, var(--warm) 62%, var(--ink)); font-weight: 600; }
  .quiet { font-size: 13px; color: var(--soft); }
  .nobody { display: grid; justify-items: center; text-align: center; gap: 6px; padding: 22px 12px 10px; }
  .nobody .badge { color: #2a1d00; background: linear-gradient(150deg, #fff0cd, #ffcf8a); margin-bottom: 4px; }
  .nobody b { font-size: 15px; font-weight: 680; }
  .nobody p { max-width: 44ch; font-size: 13px; color: var(--soft); }

  /* ---- Step 3: the leagues, lowest to highest: a list in a narrow pane, a row of five in a wide one ---- */
  .track { list-style: none; margin: 0; padding: 0; display: grid; gap: 7px; }
  .track li { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 1px 12px; padding: 9px 14px 10px; border-radius: 12px;
    border: 1px solid var(--line); border-left: 4px solid var(--lc); }
  .track li.here { border-color: var(--lc); background: color-mix(in srgb, var(--lc) 14%, transparent); }
  /* (display, size, mask: the phone app's own page uses .mark for its logo.) */
  .mark { grid-column: 1 / -1; display: block; width: auto; height: auto; -webkit-mask: none; mask: none;
    font-size: 12px; font-weight: 720; color: color-mix(in srgb, var(--lc) 50%, var(--ink)); }
  .mark:empty { display: none; }
  .track b { grid-column: 1; font-size: 14.5px; font-weight: 700; }
  .track small { grid-column: 1; font-size: 12.5px; color: var(--soft); }
  .prize { grid-column: 2; grid-row: 1 / span 2; display: inline-flex; align-items: center; gap: 5px; font-size: 14px; font-weight: 720; font-variant-numeric: tabular-nums; }
  .track li.here .prize { grid-row: 2 / span 2; }
  @container rewards (min-width: 640px) {
    .track { grid-template-columns: repeat(5, minmax(0, 1fr)); gap: 8px; }
    .track li { grid-template-columns: 1fr; align-content: start; gap: 3px; padding: 10px 12px 12px; border-left-width: 1px; border-top: 4px solid var(--lc); }
    .mark { min-height: 18px; }
    .mark:empty { display: block; }
    .prize, .track li.here .prize { grid-column: 1; grid-row: auto; margin-top: 4px; }
  }

  /* ---- Narrower sheets ---- */
  @container arena (max-width: 940px) {
    .cols { grid-template-columns: 1fr; grid-template-rows: none; grid-template-areas: "team" "challenge" "rewards" "lately"; }
    .season { grid-template-columns: auto minmax(0, 1fr); }
    .qualify { grid-column: 1 / -1; }
  }
  @container arena (max-width: 680px) {
    .how ol { grid-template-columns: 1fr; gap: 8px; }
    .season { grid-template-columns: 1fr; }
    .standing { grid-template-columns: auto 1fr; align-items: baseline; column-gap: 12px; }
    .league { grid-column: 1 / -1; }
  }
  @container arena (max-width: 520px) {
    .panel { padding: 14px; }
    .season { padding-left: 18px; }
    .head p { grid-column: 1 / -1; }
    .roster { grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
    .unit { padding-inline: 4px; }
    /* One line a player: the rating moves in under the name, the button stays at the thumb. */
    .ranking li { gap: 10px; }
    .score, .record { display: none; }
    .who small { flex-direction: column; align-items: flex-start; gap: 1px; }
    .who small > span + span::before { content: none; }
    .inline-score { display: inline; order: -1; font-size: 13px; }
    .act { justify-items: center; }
    .foot .go { flex: 1 1 100%; }
    .what { min-width: 0; }
    .choices { flex-basis: 100%; }
    .choices .go { flex: 1; }
  }

  /* ---- On a phone: bigger targets, nothing under 13px, and what a tap answered kept in view ---- */
  .touch { padding: 14px var(--gutter, 18px) calc(26px + var(--safe-bottom, 0px)); }
  .touch .go, .touch .go.small, .touch .ghost { min-height: 44px; }
  .touch .trouble .icon { min-width: 44px; min-height: 44px; margin: -10px -10px -10px 0; display: grid; place-items: center; }
  .touch .unit { padding-block: 14px 12px; }
  .touch .tags, .touch .who small, .touch .act small, .touch .track small, .touch .choices small, .touch .score small, .touch .mark { font-size: 13px; }
  .touch .you { font-size: 12.5px; }
  /* (clear of the phone's top bar, which also carries the Adventure/Arena switch: about 116px under the status bar) */
  .touch .result, .touch .trouble { scroll-margin: calc(var(--safe-top, 0px) + 130px) 0 calc(var(--safe-bottom, 0px) + 16px); }
  .touch .result { align-items: flex-start; }
  .touch .choices .ghost { flex: none; }

  /* ---- A phone that knows the game: the steps by name only, the saved team in one line ---- */
  .arena.touch .how.brief ol { grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
  .arena.touch .how.brief li { flex-direction: column; align-items: center; gap: 6px; padding: 10px 6px; text-align: center; }
  .arena.touch .how.brief .txt span { display: none; }
  .arena.touch .how.brief .txt b { font-size: 13px; line-height: 1.25; }
  .lineup { display: flex; align-items: center; gap: 12px; }
  .lineup .faces { flex: none; display: flex; }
  .lineup .faces :global(svg), .lineup .faces :global(canvas), .lineup .faces > :global(*) { margin-inline-start: -8px; }
  .lineup .faces > :global(*:first-child) { margin-inline-start: 0; }
  .lineup .names { flex: 1; min-width: 0; display: grid; gap: 1px; }
  .lineup .names b { font-size: 14.5px; font-weight: 680; }
  .lineup .names small { font-size: 13px; color: var(--soft); }

  /* ---- Last season, and recent battles ---- */
  .last { display: flex; align-items: center; gap: 12px; padding: 11px 16px; border-radius: 14px;
    border: 1px solid color-mix(in srgb, var(--lc) 45%, var(--stroke)); background: color-mix(in srgb, var(--lc) 9%, transparent); }
  .last.waiting { border-color: color-mix(in srgb, var(--warm) 60%, var(--stroke)); background: color-mix(in srgb, var(--warm) 10%, transparent); }
  .last .badge { flex: none; width: 34px; height: 34px; border-radius: 50%; display: grid; place-items: center;
    background: color-mix(in srgb, var(--lc) 26%, transparent); color: var(--ink); }
  .last p { display: grid; gap: 2px; }
  .last b { font-size: 14px; font-weight: 660; }
  .last span { font-size: 13px; color: var(--soft); }
  .rewards .tip { margin-top: 12px; }
  .num.plain { background: color-mix(in srgb, var(--gold) 22%, transparent); color: var(--ink); }
  .log { list-style: none; margin: 0; padding: 0; display: grid; }
  .log li { display: flex; align-items: center; gap: 11px; min-height: 44px; padding: 7px 2px;
    border-top: 1px solid color-mix(in srgb, var(--gold) 22%, var(--stroke)); }
  .log .side { flex: none; width: 30px; height: 30px; border-radius: 50%; display: grid; place-items: center;
    border: 1px solid var(--line); color: var(--soft); }
  .log li.won .side { border-color: color-mix(in srgb, var(--mint) 70%, var(--stroke)); color: var(--mint); }
  .log .said { flex: 1; min-width: 0; display: grid; }
  .log .said b { font-size: 13.5px; font-weight: 640; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .log .said small { font-size: 12.5px; color: var(--soft); }
  .log em { flex: none; font-style: normal; font-weight: 720; font-variant-numeric: tabular-nums; font-size: 13.5px; }
  .log em.up { color: var(--mint); }
  .log em.down { color: var(--warm); }
</style>
