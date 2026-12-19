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
  type Me = Omit<Row, 'rank' | 'name' | 'left_today'> & { rank: number | null; name?: string; defence?: number[] };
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
  const SPARK = { name: 'Spark', min: 0, range: 'Under 1,100', reward: 20, color: '#9fb4d8' };
  const LEAGUES = [
    SPARK,
    { name: 'Flare', min: 1100, range: '1,100 and up', reward: 60, color: '#ff9b5c' },
    { name: 'Nova', min: 1300, range: '1,300 and up', reward: 150, color: '#b9a6ff' },
    { name: 'Supernova', min: 1500, range: '1,500 and up', reward: 300, color: '#ffcf6a' },
    { name: 'Prism', min: 1700, range: '1,700 and up, top 10', reward: 500, color: '#7ef0d6' },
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
  let teamTrouble = $state('');
  let fighting = $state<number | null>(null);
  let result = $state<Result | null>(null);
  let trouble = $state('');
  let resultEl = $state<HTMLElement>();
  /** Rated battles left today per player, as the last fight with them said; the ranking's own figure wins when it has one. */
  let leftAfter = $state<Record<number, number>>({});
  let now = $state(Math.floor(Date.now() / 1000));

  const say = (e: unknown, fallback: string) => {
    const text = typeof e === 'string' ? e : (e as { message?: string } | null)?.message;
    if (!text) return fallback;
    if (/^sign in (required|first)/i.test(text)) return 'Sign in to Orien first, then try again.';
    return text;
  };
  const fmt = (n: number) => n.toLocaleString('en-US');
  const names = new Intl.ListFormat('en-GB', { style: 'long', type: 'conjunction' });
  /** "Nova, Pip and Juno beat Sol and Bramble in 14 turns", with as much of it as the server told. */
  function story(r: Result) {
    const turns = r.rounds ? ` in ${r.rounds} ${r.rounds === 1 ? 'turn' : 'turns'}` : '';
    if (r.mine?.length && r.theirs?.length) {
      const [winners, losers] = r.won ? [r.mine, r.theirs] : [r.theirs, r.mine];
      return `${names.format(winners)} beat ${names.format(losers)}${turns}.`;
    }
    return r.rounds ? `The battle took ${r.rounds} ${r.rounds === 1 ? 'turn' : 'turns'}.` : '';
  }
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

  async function load() {
    refreshing = true;
    try {
      const fresh = await call('GET', '/battle/arena') as Board;
      board = fresh;
      failed = '';
      now = Math.floor(Date.now() / 1000);
      const held = fresh.me?.defence?.filter(id => oriens.some(o => o.id === id));
      if (held?.length) {
        savedTeam = held;
        if (!changedByHand) selected = [...held];
      } else if (!changedByHand && !selected.length) {
        // No saved team yet: offer the first three, one tap from saved.
        selected = oriens.slice(0, 3).map(o => o.id);
      }
    } catch (e) {
      const text = say(e, 'The Arena could not be loaded.');
      if (board) trouble = text; else failed = text;
    } finally { refreshing = false; }
  }

  onMount(() => { void load(); });

  function toggle(id: number) {
    teamTrouble = '';
    if (selected.includes(id)) { selected = selected.filter(x => x !== id); full = false; }
    else if (selected.length < 3) { selected = [...selected, id]; full = false; }
    else { full = true; return; }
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
      await load();
    } catch (e) {
      teamTrouble = say(e, 'Your team could not be saved. Try again.');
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
      if (res.left_today != null) leftAfter = { ...leftAfter, [defender]: res.left_today };
      await load();
    } catch (e) {
      trouble = say(e, 'The battle could not start. Try again.');
    } finally { fighting = null; }
    await tick();
    resultEl?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  }

  const leftOf = (row: Row) => row.left_today ?? leftAfter[row.account];
  const leftWith = (account: number) => board?.leaderboard.find(r => r.account === account)?.left_today ?? leftAfter[account];
</script>

<div class="arena" class:touch>
  {#if !board}
    <div class="state" role="status">
      {#if failed}
        <p>{failed}</p>
        <button class="ghost" onclick={load}><RefreshCw size={14}/>Try again</button>
      {:else}
        <p>Loading the Arena…</p>
      {/if}
    </div>
  {:else}
    <div class="flow">
      <!-- How it works: the whole game in three lines, ticked off as you go. -->
      <section class="how" aria-label="How the Arena works">
        <h3>How the Arena works</h3>
        <ol>
          <li class:done={joined}>
            <span class="num" aria-hidden="true">{#if joined}<Check size={14}/>{:else}1{/if}</span>
            <span class="txt"><b>Pick your team</b><span>Choose up to 3 Oriens. They attack and defend for you.</span></span>
          </li>
          <li class:done={battles > 0}>
            <span class="num" aria-hidden="true">{#if battles > 0}<Check size={14}/>{:else}2{/if}</span>
            <span class="txt"><b>Challenge players</b><span>The battle plays out by itself, right away. Win to raise your rating.</span></span>
          </li>
          <li class:done={toGo === 0}>
            <span class="num" aria-hidden="true">{#if toGo === 0}<Check size={14}/>{:else}3{/if}</span>
            <span class="txt"><b>Earn Rays each season</b><span>Fight {qualify} battles in a 4-week season to get Rays for your league.</span></span>
          </li>
        </ol>
      </section>

      <!-- Your season: where you stand, and what is left to do. -->
      <section class="panel season" style:--lc={league.color} aria-label="Your season">
        <div class="standing">
          <span class="league"><i></i>{league.name} league</span>
          <strong>{fmt(rating)}</strong>
          <span class="sub">
            {#if !joined}Starting rating{:else if me?.rank != null}Rating · Rank #{me.rank}{:else}Rating{/if}
          </span>
        </div>
        {#if joined}
          <dl class="facts">
            <div><dt>Record</dt><dd>{me?.wins ?? 0} {me?.wins === 1 ? 'win' : 'wins'} · {me?.losses ?? 0} {me?.losses === 1 ? 'loss' : 'losses'}</dd></div>
            <div>
              <dt>Next league</dt>
              <dd>{#if next}{fmt(next.min - rating)} more rating for {next.name}{#if next.name === 'Prism'} (top 10 only){/if}{:else}You are in the top league{/if}</dd>
            </div>
            <div><dt>Season ends</dt><dd><Clock size={14}/>{daysLeft === 0 ? 'today' : daysLeft === 1 ? 'tomorrow' : `in ${daysLeft} days`}</dd></div>
          </dl>
        {:else}
          <p class="welcome">
            <b>You are not in the ranking yet.</b>
            Save your team in step 1 to join. Everyone starts at {fmt(START)} rating, and this season ends
            {daysLeft === 0 ? 'today' : daysLeft === 1 ? 'tomorrow' : `in ${daysLeft} days`}.
          </p>
        {/if}
        <div class="qualify">
          <div class="qhead"><b>Battles this season</b><span>{battles} / {qualify}</span></div>
          <div class="bar" role="progressbar" aria-valuemin={0} aria-valuemax={qualify} aria-valuenow={Math.min(battles, qualify)}>
            <i style:width="{Math.min(100, battles / qualify * 100)}%"></i>
          </div>
          <p>
            {#if toGo === 0}
              Your league reward right now: <span class="rays"><Ray size={14}/>{reward} Rays</span>
            {:else}
              Fight {toGo} more {toGo === 1 ? 'battle' : 'battles'} to earn your league’s reward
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
              <h3 id="arena-team">Your team</h3>
              <p>This team attacks and defends for you. Tap an Orien to add it or take it out.</p>
            </div>
            {#if oriens.length}<span class="count" aria-label="{selected.length} of 3 picked">{selected.length} of 3</span>{/if}
          </header>
          {#if oriens.length}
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
                    {#if o.battle_level}<span>Lv. {o.battle_level}</span>{/if}
                  </span>
                </button>
              {/each}
            </div>
            <div class="foot">
              <p class="reason" class:warn={!!teamTrouble || full} role="status">
                {#if teamTrouble}{teamTrouble}
                {:else if full}Your team is full. Take one out to add another.
                {:else if teamState === 'empty'}Pick at least one Orien.
                {:else if teamState === 'saved'}This team is fighting for you now.
                {:else if teamState === 'changed'}You changed your team. Save it to use it.
                {:else if joined}Save to set who fights for you.
                {:else}Save your team to join the ranking at {fmt(START)} rating.{/if}
              </p>
              <button class="go" class:done={teamState === 'saved' && !saving} disabled={saving || teamState === 'empty' || teamState === 'saved'} onclick={saveTeam}>
                {#if saving}Saving…
                {:else if teamState === 'saved'}<Check size={15}/>Team saved
                {:else}<Shield size={15}/>{teamState === 'changed' ? 'Update team' : 'Save team'}{/if}
              </button>
            </div>
          {:else}
            <p class="lonely">You need an Orien to play. Adopt one in the Orienverse first, then come back.</p>
          {/if}
        </section>

        <!-- Step 2: pick someone and battle. -->
        <section class="panel step challenge" aria-labelledby="arena-challenge">
          <header>
            <span class="num" aria-hidden="true">2</span>
            <div class="head">
              <h3 id="arena-challenge">Challenge a player</h3>
              <p>The battle plays out by itself, right away: your team against theirs, in calm weather with no class bonus. You can battle the same player for rating {daily} times a day.</p>
            </div>
            <button class="ghost" disabled={refreshing} onclick={load} title="Refresh the ranking"><RefreshCw size={14}/>Refresh</button>
          </header>

          {#if result}
            {@const left = leftWith(result.defender)}
            <div class="result" class:won={result.won} role="status" bind:this={resultEl}>
              <span class="badge" aria-hidden="true">{#if result.won}<Trophy size={22}/>{:else}<Shield size={22}/>{/if}</span>
              <div class="what">
                <b>{result.won ? `You won against ${result.name}!` : `You lost to ${result.name}.`}</b>
                <p class="change">
                  <span>Rating</span>
                  <span class="was">{fmt(result.before)}</span>
                  <ArrowRight size={15}/>
                  <strong>{fmt(result.after)}</strong>
                  <em class:up={result.delta > 0} class:down={result.delta < 0}>{result.delta > 0 ? '+' : ''}{result.delta}</em>
                </p>
                {#if story(result)}<p class="story">{story(result)}</p>{/if}
                <p class="after">
                  {result.league} league.
                  {#if result.won}Keep going to climb the ranking.{:else}Try a different team, or pick a player with a lower rating.{/if}
                </p>
              </div>
              <div class="choices">
                <button class="go small" disabled={fighting != null || left === 0} onclick={() => fight(result!.defender, result!.name)}>
                  <Swords size={14}/>{fighting === result.defender ? 'Battling…' : 'Battle again'}
                </button>
                <button class="ghost" onclick={() => result = null}>Close</button>
                {#if left === 0}<small>No rated battles left with {result.name} today.</small>{/if}
              </div>
            </div>
          {/if}
          {#if trouble}
            <div class="trouble" role="alert">
              <Info size={18}/>
              <p>{trouble}</p>
              <button class="icon" aria-label="Dismiss" onclick={() => trouble = ''}><X size={16}/></button>
            </div>
          {/if}

          {#if !oriens.length}
            <p class="tip"><Info size={15}/>You need an Orien before you can battle.</p>
          {:else if !joined && others > 0}
            <p class="tip"><Info size={15}/>Save your team first, so you choose who fights. Without one, your first three Oriens go in.</p>
          {/if}

          {#if board.leaderboard.length}
            <ol class="ranking">
              {#each board.leaderboard as row (row.account)}
                {@const mine = row.account === myId}
                {@const left = leftOf(row)}
                <li class:me={mine} style:--lc={leagueColor(row.league)}>
                  <span class="rank" class:top={row.rank <= 3} aria-label="Rank {row.rank}">{row.rank}</span>
                  <span class="who">
                    <b>{row.name}{#if mine}<span class="you">You</span>{/if}</b>
                    <small>
                      <span class="lg"><i></i>{row.league}</span>
                      <span class="inline-score">{fmt(row.rating)} rating</span>
                      <span class="record">{row.wins} {row.wins === 1 ? 'win' : 'wins'} · {row.losses} {row.losses === 1 ? 'loss' : 'losses'}</span>
                    </small>
                  </span>
                  <span class="score"><strong>{fmt(row.rating)}</strong><small>rating</small></span>
                  {#if !mine}
                    <span class="act">
                      <button class="go small" disabled={fighting != null || !oriens.length || left === 0} onclick={() => fight(row.account, row.name)}>
                        <Swords size={14}/>{fighting === row.account ? 'Battling…' : 'Challenge'}
                      </button>
                      {#if left != null}
                        <small class:none={left === 0}>{left === 0 ? 'None left today' : `${left} of ${daily} left today`}</small>
                      {/if}
                    </span>
                  {/if}
                </li>
              {/each}
            </ol>
            {#if others === 0}
              <p class="quiet">You are the only one here so far. Others can challenge you as soon as they join.</p>
            {/if}
          {:else}
            <div class="nobody">
              <span class="badge" aria-hidden="true"><Trophy size={24}/></span>
              <b>No one is in the ranking yet</b>
              <p>Save your team and you will be the first. Others can challenge you as soon as they join.</p>
            </div>
          {/if}
        </section>

        <!-- Step 3: what the season pays. -->
        <section class="panel step rewards" aria-labelledby="arena-rewards">
          <header>
            <span class="num" aria-hidden="true">3</span>
            <div class="head">
              <h3 id="arena-rewards">Season rewards</h3>
              <p>When the 4-week season ends, everyone with {qualify} or more battles gets Rays for the league they are in. The higher your rating, the better the league.</p>
            </div>
          </header>
          <ol class="track">
            {#each LEAGUES as lg (lg.name)}
              {@const here = lg.name === league.name}
              <li class:here style:--lc={lg.color}>
                <span class="mark">{#if here}{joined ? 'You are here' : 'You start here'}{/if}</span>
                <b>{lg.name}</b>
                <small>{lg.range}</small>
                <span class="prize"><Ray size={14}/>{lg.reward} Rays</span>
              </li>
            {/each}
          </ol>
        </section>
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
  .how li { display: flex; align-items: flex-start; gap: 11px; padding: 12px 14px; border-radius: 14px;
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
  .step > header { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; grid-template-rows: minmax(36px, auto) auto; align-items: center; gap: 2px 12px; }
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
  .facts > div { display: grid; grid-template-columns: 92px minmax(0, 1fr); align-items: baseline; column-gap: 12px; }
  .facts dt { font-size: 13px; color: var(--soft); }
  .facts dd { margin: 0; display: inline-flex; align-items: center; gap: 5px; font-size: 13.5px; font-weight: 640; }
  .welcome { font-size: 13.5px; color: var(--soft); max-width: 52ch; }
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
    grid-template-areas: "team challenge" "rewards challenge"; }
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
  .mark { grid-column: 1 / -1; font-size: 12px; font-weight: 720; color: color-mix(in srgb, var(--lc) 50%, var(--ink)); }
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
    .cols { grid-template-columns: 1fr; grid-template-rows: none; grid-template-areas: "team" "challenge" "rewards"; }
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
    .choices { flex-basis: 100%; }
    .choices .go { flex: 1; }
  }

  /* ---- On a phone: bigger targets ---- */
  .touch { padding: 14px var(--gutter, 18px) calc(26px + var(--safe-bottom, 0px)); }
  .touch .go, .touch .go.small, .touch .ghost { min-height: 44px; }
  .touch .unit { padding-block: 14px 12px; }
</style>
