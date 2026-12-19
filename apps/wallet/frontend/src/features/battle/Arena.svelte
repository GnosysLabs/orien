<script lang="ts">
  import { onMount } from 'svelte';

  type Row = {
    rank: number; account: number; name: string; rating: number;
    wins: number; losses: number; battles: number; qualified: boolean;
    league: string; reward: number;
  };
  type Board = { season: number; qualify: number; leaderboard: Row[] };

  let { call, viewerId, oriens = [] }: {
    call: (method: 'GET' | 'POST', path: string, body?: unknown) => Promise<any>;
    viewerId?: number | null;
    oriens?: { id: number; name: string }[];
  } = $props();

  let board = $state<Board | null>(null);
  let selected = $state<number[]>([]);
  let busy = $state(false);
  let notice = $state('');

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
    if (selected.includes(id)) selected = selected.filter(x => x !== id);
    else if (selected.length < 3) selected = [...selected, id];
  }

  async function saveDefence() {
    if (!selected.length || busy) return;
    busy = true;
    notice = '';
    try {
      await call('POST', '/battle/arena/defence', { oriens: selected });
      notice = 'Defence team saved!';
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
      notice = `${res.outcome === 'won' ? 'Won' : 'Lost'} vs ${name}! Rating ${res.rating} (${sign}${res.delta}) · ${res.league}`;
      await load();
    } catch (e: any) {
      notice = e?.message || 'Could not start arena battle.';
    } finally { busy = false; }
  }
</script>

<section class="arena" aria-label="Carnival Arena">
  <div class="head">
    <div class="name">
      <small>{board ? `Season ${board.season} · Calm weather` : 'Loading…'}</small>
      <h3>Carnival Arena</h3>
      {#if board}<span>{board.qualify}+ battles to qualify for the season's Rays</span>{/if}
    </div>
    <button class="action tiny" disabled={busy} onclick={load}>Refresh</button>
  </div>

  {#if notice}<p class="note" role="status">{notice}</p>{/if}

  {#if oriens.length}
    <div class="defence">
      <h4>Defence team <span>pick 1–3</span></h4>
      <div class="chips">
        {#each oriens as o (o.id)}
          <button type="button" class="chip" class:on={selected.includes(o.id)} onclick={() => toggle(o.id)}>{o.name}</button>
        {/each}
      </div>
      <button class="action tiny save" disabled={busy || !selected.length} onclick={saveDefence}>Save defence</button>
    </div>
  {/if}

  {#if board?.leaderboard.length}
    <ol class="board">
      {#each board.leaderboard as row (row.account)}
        <li class:me={row.account === viewerId}>
          <span class="rank"><i>{row.rank}</i></span>
          <span class="who">
            <b>{row.name}</b>
            <small>{row.league} · {row.wins}W–{row.losses}L · {row.reward} Rays</small>
          </span>
          <span class="rating">{row.rating}</span>
          {#if row.account !== viewerId}
            <button class="action tiny" disabled={busy} onclick={() => fight(row.account, row.name)}>Challenge</button>
          {/if}
        </li>
      {/each}
    </ol>
  {:else if board}
    <p class="empty">No challengers yet this season. Save a defence team to appear on the board.</p>
  {/if}
</section>

<style>
  /* Same language as the adventure: no boxes, hairlines edge to edge, words keep the gutter. */
  .arena { grid-column: 1 / -1; display: grid; border-top: 1px solid var(--stroke); }
  .arena > * { padding-inline: var(--gutter, 18px); }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding-block: 16px; border-bottom: 1px solid var(--stroke); }
  .name { display: grid; gap: 2px; border-inline-start: 3px solid #ffcf6a; padding-inline-start: 12px; min-width: 0; }
  .name small { color: color-mix(in srgb, #ffcf6a 75%, var(--ink)); font-size: 12px; font-weight: 600; }
  h3 { margin: 0; font-size: 15.5px; font-weight: 650; letter-spacing: -.015em; line-height: 1.25; }
  .name span { color: var(--dim); font-size: 12.5px; }
  .note { margin: 0; padding-block: 11px; font-size: 13px; color: var(--ink); border-bottom: 1px solid var(--stroke); }
  .empty { margin: 0; padding-block: 18px; font-size: 13px; color: var(--dim); }
  .defence { display: grid; gap: 10px; padding-block: 14px; border-bottom: 1px solid var(--stroke); }
  h4 { margin: 0; font-size: 12.5px; font-weight: 600; color: var(--dim); }
  h4 span { font-weight: 400; margin-inline-start: 6px; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { padding: 4px 11px; border-radius: 999px; font-size: 12.5px; background: none; border: 1px solid var(--stroke); color: var(--dim); }
  .chip.on { color: var(--ink); border-color: color-mix(in srgb, #ffcf6a 60%, var(--stroke)); background: color-mix(in srgb, #ffcf6a 12%, transparent); }
  .save { justify-self: start; }
  .board { list-style: none; margin: 0; padding: 0; }
  li { display: flex; align-items: center; gap: 12px; padding: 10px var(--gutter, 18px); border-bottom: 1px solid var(--stroke); }
  li.me { background: color-mix(in srgb, #ffcf6a 8%, transparent); box-shadow: inset 3px 0 0 #ffcf6a; }
  .rank { flex: none; width: 32px; height: 32px; display: grid; place-items: center; font-size: 12.5px; font-weight: 720; color: var(--dim); position: relative; isolation: isolate; font-style: normal; }
  .rank i { font-style: normal; font-variant-numeric: tabular-nums; }
  .rank::before { content: ''; position: absolute; inset: 0; z-index: -1; background: color-mix(in srgb, var(--ink) 10%, transparent);
    clip-path: polygon(50% 0, 93% 25%, 93% 75%, 50% 100%, 7% 75%, 7% 25%); }
  li:nth-child(1) .rank { color: #15121e; }
  li:nth-child(1) .rank::before { background: #ffcf6a; }
  .who { flex: 1; min-width: 0; display: grid; gap: 1px; }
  .who b { font-size: 13.5px; font-weight: 640; }
  .who small { font-size: 12px; color: var(--dim); }
  .rating { font-weight: 700; font-variant-numeric: tabular-nums; font-size: 15px; }
</style>
