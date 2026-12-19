<script lang="ts">
  import { onMount } from 'svelte';
  import Trophy from '@lucide/svelte/icons/trophy';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Shield from '@lucide/svelte/icons/shield';
  import Swords from '@lucide/svelte/icons/swords';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Sun from '@lucide/svelte/icons/sun';
  import Check from '@lucide/svelte/icons/check';
  import Orien from '../pets/Orien.svelte';
  import ClassTag from './ClassTag.svelte';
  import type { Evo, Stage } from '../pets/orien.ts';
  import type { Outfit } from '../pets/outfits.ts';
  import type { ClassKey } from './battle.ts';
  import Ray from '../../components/Ray.svelte';

  type ArenaOrien = {
    id: number; name: string; seed?: number; stage?: Stage; evo?: Evo;
    outfit?: Outfit | null; class?: ClassKey; battle_level?: number;
  };
  type Row = {
    rank: number; account: number; name: string; rating: number;
    wins: number; losses: number; battles: number; qualified: boolean;
    league: string; reward: number;
  };
  type Board = { season: number; qualify: number; leaderboard: Row[] };

  const LEAGUES = [
    { name: 'Spark', range: 'Under 1,100', reward: 20, color: '#9fb4d8' },
    { name: 'Flare', range: '1,100+', reward: 60, color: '#ff9b5c' },
    { name: 'Nova', range: '1,300+', reward: 150, color: '#b9a6ff' },
    { name: 'Supernova', range: '1,500+', reward: 300, color: '#ffcf6a' },
    { name: 'Prism', range: '1,700+ · Top 10', reward: 500, color: '#7ef0d6' },
  ];

  let { call, viewerId, oriens = [] }: {
    call: (method: 'GET' | 'POST', path: string, body?: unknown) => Promise<any>;
    viewerId?: number | null;
    oriens?: ArenaOrien[];
  } = $props();

  let board = $state<Board | null>(null);
  let selected = $state<number[]>([]);
  let busy = $state(false);
  let saved = $state(false);
  let notice = $state('');

  const myRow = $derived(board?.leaderboard.find(r => r.account === viewerId) ?? null);

  async function load() {
    try {
      board = await call('GET', '/battle/arena') as Board;
      if (!selected.length && oriens.length) selected = oriens.slice(0, 3).map(o => o.id);
    } catch (e: any) {
      notice = e?.message || 'Could not load Carnival Arena.';
    }
  }

  onMount(() => { void load(); });

  function toggle(id: number) {
    saved = false;
    if (selected.includes(id)) selected = selected.filter(x => x !== id);
    else if (selected.length < 3) selected = [...selected, id];
  }

  async function saveDefence() {
    if (!selected.length || busy) return;
    busy = true;
    notice = '';
    saved = false;
    try {
      await call('POST', '/battle/arena/defence', { oriens: selected });
      saved = true;
      notice = 'Defence team saved — you’re on the Carnival Arena ladder!';
      await load();
    } catch (e: any) {
      notice = e?.message || 'Could not save defence team.';
    } finally { busy = false; }
  }

  async function fight(defender: number, name: string) {
    if (busy) return;
    busy = true;
    notice = '';
    try {
      const res = await call('POST', '/battle/arena/fight', { defender });
      const sign = res.delta >= 0 ? '+' : '';
      notice = `${res.outcome === 'won' ? 'Victory' : 'Defeat'} vs ${name} — Rating ${res.rating} (${sign}${res.delta}) · ${res.league}`;
      await load();
    } catch (e: any) {
      notice = e?.message || 'Could not start arena battle.';
    } finally { busy = false; }
  }

  const leagueColor = (name: string) => LEAGUES.find(l => l.name === name)?.color ?? '#9fb4d8';
</script>

<div class="arena-shell">
  <!-- Quick status & rules bar -->
  <div class="arena-meta">
    <div class="meta-chips">
      <span class="pill accent"><Trophy size={14}/>{board ? `Season ${board.season}` : 'Loading…'}</span>
      <span class="pill"><Sun size={14}/>Calm weather</span>
      <span class="pill"><Swords size={14}/>{board ? `${board.qualify}+ battles to qualify` : '10+ battles'}</span>
      <span class="pill"><Sparkles size={14}/>3× same foe / day</span>
    </div>
    <button class="action tiny refresh" disabled={busy} onclick={load}><RefreshCw size={13}/>Refresh</button>
  </div>

  {#if notice}<p class="banner-note" class:ok={saved} role="status">{#if saved}<Check size={15}/>{/if}{notice}</p>{/if}

  <!-- Main 2-column dashboard -->
  <div class="arena-grid">
    <!-- Left: Defence team picker with real Orien portraits -->
    <section class="panel-card defence-card">
      <div class="card-head">
        <div class="card-title">
          <span class="icon-badge"><Shield size={16}/></span>
          <div>
            <h3>Your defence team</h3>
            <small>Pick 1–3 Oriens — the computer defends for you while you’re away.</small>
          </div>
        </div>
        <span class="slots-count">{selected.length}/3</span>
      </div>

      {#if oriens.length}
        <div class="roster">
          {#each oriens as o (o.id)}
            {@const on = selected.includes(o.id)}
            <button type="button" class="unit" class:on onclick={() => toggle(o.id)} aria-pressed={on}>
              {#if on}<span class="tick" aria-hidden="true"><Check size={12}/></span>{/if}
              {#if o.seed != null}
                <Orien seed={o.seed} stage={o.stage ?? 'Regular'} evo={o.evo ?? 0} outfit={o.outfit} size={58} portrait/>
              {/if}
              <b>{o.name}</b>
              <span class="tags">
                {#if o.class}<ClassTag of={o.class} size={11}/>{/if}
                {#if o.battle_level}<small>Lv.{o.battle_level}</small>{/if}
              </span>
            </button>
          {/each}
        </div>
        <div class="card-foot">
          <span class="hint">{selected.length ? `${selected.length} selected for defence` : 'Choose at least 1 Orien'}</span>
          <button class="action primary" disabled={busy || !selected.length} onclick={saveDefence}>
            <Shield size={15}/>{busy ? 'Saving…' : 'Save defence'}
          </button>
        </div>
      {:else}
        <p class="empty-inline">Adopt an Orien first to set a Carnival Arena defence team.</p>
      {/if}
    </section>

    <!-- Right: Your standing summary -->
    <section class="panel-card standing-card">
      <div class="card-head">
        <div class="card-title">
          <span class="icon-badge gold"><Trophy size={16}/></span>
          <div>
            <h3>Your standing</h3>
            <small>Starts at 1,000 rating every season.</small>
          </div>
        </div>
      </div>
      {#if myRow}
        <div class="my-stats">
          <div class="big-rating" style:--lc={leagueColor(myRow.league)}>
            <span>{myRow.league}</span>
            <strong>{myRow.rating}</strong>
            <small>Rank #{myRow.rank}</small>
          </div>
          <dl>
            <div><dt>Record</dt><dd>{myRow.wins}W – {myRow.losses}L</dd></div>
            <div><dt>Season reward</dt><dd><Ray size={13}/>{myRow.reward} Rays</dd></div>
            <div><dt>Qualified</dt><dd>{myRow.qualified ? 'Yes' : `${myRow.battles} / ${board?.qualify ?? 10}`}</dd></div>
          </dl>
        </div>
      {:else}
        <div class="my-stats empty-standing">
          <strong>1,000</strong>
          <small>Unranked · Save your defence team on the left to join the ladder.</small>
        </div>
      {/if}
    </section>
  </div>

  <!-- League Tiers strip -->
  <section class="tiers">
    <h4>Season league rewards <small>Paid every 4 weeks with 10+ battles</small></h4>
    <div class="tier-grid">
      {#each LEAGUES as lg (lg.name)}
        <div class="tier" style:--lc={lg.color}>
          <span class="dot"></span>
          <b>{lg.name}</b>
          <small>{lg.range}</small>
          <span class="prize"><Ray size={13}/>{lg.reward} Rays</span>
        </div>
      {/each}
    </div>
  </section>

  <!-- Leaderboard -->
  <section class="panel-card ladder">
    <div class="card-head">
      <div class="card-title">
        <span class="icon-badge"><Swords size={16}/></span>
        <div>
          <h3>Season leaderboard</h3>
          <small>{board ? `${board.leaderboard.length} trainer${board.leaderboard.length === 1 ? '' : 's'} ranked` : 'Loading…'}</small>
        </div>
      </div>
      <button class="action tiny save" disabled={busy || !selected.length} onclick={saveDefence}>Save defence</button>
    </div>
    {#if board?.leaderboard.length}
      <ol class="board">
        {#each board.leaderboard as row (row.account)}
          <li class:me={row.account === viewerId} style:--lc={leagueColor(row.league)}>
            <span class="rank" class:top={row.rank <= 3}>#{row.rank}</span>
            <span class="who">
              <b>{row.name} {#if row.account === viewerId}<span class="you">You</span>{/if}</b>
              <small><span class="lg-pill">{row.league}</span> · {row.wins}W–{row.losses}L · {row.reward} Rays</small>
            </span>
            <span class="rating">{row.rating}</span>
            {#if row.account !== viewerId}
              <button class="action primary tiny" disabled={busy} onclick={() => fight(row.account, row.name)}>
                <Swords size={13}/>Challenge
              </button>
            {/if}
          </li>
        {/each}
      </ol>
    {:else if board}
      <div class="empty-ladder">
        <span class="empty-orb"><Trophy size={26}/></span>
        <b>No challengers yet this season</b>
        <p>Save a defence team above to claim the first spot on the ladder — anyone can challenge your team once it’s posted.</p>
      </div>
    {/if}
  </section>
</div>

<style>
  /* Same language as the adventure: everything on its glass, no filled boxes, hairlines edge to edge, words keep the gutter. */
  .arena-shell { display: grid; padding-bottom: 28px; }
  .arena-meta { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 10px;
    padding: 12px var(--gutter, 18px); border-bottom: 1px solid var(--stroke); }
  .meta-chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .pill { display: inline-flex; align-items: center; gap: 6px; padding: 4px 11px; border-radius: 999px; font-size: 12px; font-weight: 560;
    background: none; border: 1px solid var(--stroke); color: var(--dim); }
  .pill.accent { color: var(--ink); border-color: color-mix(in srgb, #ffcf6a 60%, var(--stroke)); background: color-mix(in srgb, #ffcf6a 12%, transparent); }
  .refresh { display: inline-flex; align-items: center; gap: 6px; }
  .banner-note { display: flex; align-items: center; gap: 8px; margin: 0; padding: 11px var(--gutter, 18px); font-size: 13px;
    color: var(--ink); border-bottom: 1px solid var(--stroke); box-shadow: inset 3px 0 0 color-mix(in srgb, #ffb35c 70%, transparent); }
  .banner-note.ok { box-shadow: inset 3px 0 0 #7ef0d6; color: color-mix(in srgb, #7ef0d6 55%, var(--ink)); }

  .arena-grid { display: grid; grid-template-columns: minmax(0, 1.55fr) minmax(240px, 1fr); border-bottom: 1px solid var(--stroke); }
  .arena-grid > .standing-card { border-inline-start: 1px solid var(--stroke); }
  @container adventure (max-width: 780px) {
    .arena-grid { grid-template-columns: 1fr; }
    .arena-grid > .standing-card { border-inline-start: 0; border-top: 1px solid var(--stroke); }
  }

  .panel-card { display: grid; gap: 14px; align-content: start; padding: 18px var(--gutter, 18px); background: none; border: 0; border-radius: 0; }
  .ladder { padding-inline: 0; padding-bottom: 0; }
  .ladder > .card-head { padding-inline: var(--gutter, 18px); }
  .card-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
  .card-title { display: flex; align-items: center; gap: 12px; }
  .card-title h3 { margin: 0; font-size: 15.5px; font-weight: 650; letter-spacing: -.015em; line-height: 1.25; }
  .card-title small { color: var(--dim); font-size: 12.5px; line-height: 1.4; }
  .icon-badge { width: 34px; height: 34px; border-radius: 10px; display: grid; place-items: center; flex: none;
    color: #1f2a52; background: linear-gradient(150deg, #e6eeff, #b9c9ff); }
  .icon-badge.gold { color: #3a2a00; background: linear-gradient(150deg, #fff1c9, #ffcf6a); }
  .slots-count { font-size: 12px; font-weight: 700; padding: 3px 10px; border-radius: 999px; border: 1px solid var(--stroke); color: var(--dim); font-variant-numeric: tabular-nums; }

  .roster { display: grid; grid-template-columns: repeat(auto-fill, minmax(110px, 1fr)); gap: 10px; }
  .unit { position: relative; display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 10px 8px;
    border-radius: 14px; background: none; border: 1px solid var(--stroke); color: var(--ink); transition: transform .12s, border-color .15s, background .15s; }
  .unit:hover { transform: translateY(-1px); border-color: color-mix(in srgb, #ffcf6a 45%, var(--stroke)); }
  .unit.on { border-color: color-mix(in srgb, #ffcf6a 75%, var(--stroke)); background: color-mix(in srgb, #ffcf6a 12%, transparent); }
  .tick { position: absolute; top: 7px; right: 7px; width: 18px; height: 18px; border-radius: 50%; display: grid; place-items: center;
    background: #ffcf6a; color: #2a1d00; }
  .unit b { font-size: 13px; font-weight: 650; }
  .tags { display: flex; align-items: center; gap: 5px; font-size: 11px; color: var(--dim); }

  .card-foot { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding-top: 12px; border-top: 1px solid var(--stroke); }
  .card-foot .hint { font-size: 12.5px; color: var(--dim); }
  .card-foot .primary { display: inline-flex; align-items: center; gap: 6px; }

  .my-stats { display: grid; gap: 12px; }
  .big-rating { display: grid; gap: 2px; padding: 4px 0 4px 14px; border-inline-start: 3px solid var(--lc); }
  .big-rating span { font-size: 12px; font-weight: 700; color: var(--lc); text-transform: uppercase; letter-spacing: .05em; }
  .big-rating strong { font-size: 30px; font-weight: 760; font-variant-numeric: tabular-nums; line-height: 1.1; letter-spacing: -.02em; }
  .big-rating small { font-size: 12px; color: var(--dim); }
  .empty-standing { display: grid; gap: 4px; padding: 4px 0 4px 14px; border-inline-start: 3px solid color-mix(in srgb, var(--ink) 18%, transparent); }
  .empty-standing strong { font-size: 30px; font-weight: 760; color: var(--dim); font-variant-numeric: tabular-nums; line-height: 1.1; }
  .empty-standing small { font-size: 12.5px; color: var(--dim); line-height: 1.4; }
  .my-stats dl { margin: 0; display: grid; font-size: 12.5px; }
  .my-stats dl > div { display: flex; justify-content: space-between; align-items: center; padding: 7px 0; border-top: 1px solid var(--stroke); }
  .my-stats dt { color: var(--dim); }
  .my-stats dd { margin: 0; font-weight: 650; display: inline-flex; align-items: center; gap: 4px; }

  .tiers { display: grid; gap: 10px; padding: 16px var(--gutter, 18px); border-bottom: 1px solid var(--stroke); }
  .tiers h4 { margin: 0; font-size: 13px; font-weight: 650; display: flex; flex-wrap: wrap; align-items: baseline; gap: 8px; }
  .tiers h4 small { font-size: 12px; font-weight: 450; color: var(--dim); }
  .tier-grid { display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); }
  @container adventure (max-width: 720px) { .tier-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); row-gap: 10px; } }
  .tier { display: grid; gap: 3px; padding: 2px 12px; border-inline-start: 3px solid var(--lc); background: none; }
  .tier .dot { display: none; }
  .tier b { font-size: 13px; font-weight: 680; color: color-mix(in srgb, var(--lc) 70%, var(--ink)); }
  .tier small { font-size: 11px; color: var(--dim); }
  .tier .prize { margin-top: 2px; display: inline-flex; align-items: center; gap: 4px; font-size: 11.5px; font-weight: 650; color: var(--ink); }

  .board { list-style: none; margin: 0; padding: 0; border-top: 1px solid var(--stroke); }
  .board li { display: flex; align-items: center; gap: 12px; padding: 10px var(--gutter, 18px); border-bottom: 1px solid var(--stroke); }
  .board li:last-child { border-bottom: 0; }
  .board li.me { background: color-mix(in srgb, var(--lc) 8%, transparent); box-shadow: inset 3px 0 0 var(--lc); }
  .rank { flex: none; width: 32px; height: 32px; display: grid; place-items: center; font-size: 12.5px; font-weight: 720; color: var(--dim);
    font-variant-numeric: tabular-nums; position: relative; isolation: isolate; }
  .rank::before { content: ''; position: absolute; inset: 0; z-index: -1; background: color-mix(in srgb, var(--ink) 10%, transparent);
    clip-path: polygon(50% 0, 93% 25%, 93% 75%, 50% 100%, 7% 75%, 7% 25%); }
  .rank.top { color: #15121e; }
  .rank.top::before { background: #ffcf6a; }
  .who { flex: 1; min-width: 0; display: grid; gap: 2px; }
  .who b { font-size: 13.5px; font-weight: 640; display: flex; align-items: center; gap: 6px; }
  .you { font-size: 10.5px; padding: 1px 7px; border-radius: 999px; border: 1px solid color-mix(in srgb, #ffcf6a 60%, var(--stroke));
    background: color-mix(in srgb, #ffcf6a 12%, transparent); color: var(--ink); font-weight: 650; }
  .who small { font-size: 12px; color: var(--dim); display: flex; align-items: center; gap: 5px; }
  .lg-pill { color: color-mix(in srgb, var(--lc) 75%, var(--ink)); font-weight: 650; }
  .rating { font-weight: 700; font-variant-numeric: tabular-nums; font-size: 15px; }

  .empty-ladder { display: flex; flex-direction: column; align-items: center; text-align: center; gap: 6px; padding: 30px var(--gutter, 18px); border-top: 1px solid var(--stroke); }
  .empty-orb { width: 46px; height: 46px; border-radius: 13px; display: grid; place-items: center; margin-bottom: 4px;
    color: #3a2a00; background: linear-gradient(150deg, #fff1c9, #ffcf6a); }
  .empty-ladder b { font-size: 14.5px; font-weight: 680; }
  .empty-ladder p { margin: 0; max-width: 46ch; font-size: 12.5px; color: var(--dim); line-height: 1.5; }
  .empty-inline { margin: 0; font-size: 13px; color: var(--dim); }
</style>
