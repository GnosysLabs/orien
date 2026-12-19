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
    <div>
      <h3>Carnival Arena</h3>
      <small>{board ? `Season ${board.season} · Calm weather · ${board.qualify}+ battles to qualify` : 'Loading…'}</small>
    </div>
    <button class="action tiny" disabled={busy} onclick={load}>Refresh</button>
  </div>

  {#if notice}<p class="note" role="status">{notice}</p>{/if}

  {#if oriens.length}
    <div class="defence">
      <small>Defence team (pick 1–3)</small>
      <div class="chips">
        {#each oriens as o (o.id)}
          <button type="button" class="chip" class:on={selected.includes(o.id)} onclick={() => toggle(o.id)}>{o.name}</button>
        {/each}
        <button class="action primary tiny" disabled={busy || !selected.length} onclick={saveDefence}>Save defence</button>
      </div>
    </div>
  {/if}

  {#if board?.leaderboard.length}
    <ol class="board">
      {#each board.leaderboard as row (row.account)}
        <li class:me={row.account === viewerId}>
          <span class="rank">#{row.rank}</span>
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
    <p class="empty">No challengers yet this season — save a defence team to appear on the board.</p>
  {/if}
</section>

<style>
  .arena { display: grid; gap: 12px; padding: 14px var(--gutter, 18px); border-top: 1px solid var(--stroke); }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  h3 { margin: 0; font-size: 16px; font-weight: 700; }
  small, .empty { font-size: 12px; color: var(--dim); margin: 0; }
  .note { margin: 0; padding: 8px 10px; border-radius: 10px; font-size: 12.5px; background: var(--surface); border: 1px solid var(--stroke); color: var(--ink); }
  .defence { display: grid; gap: 6px; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .chip { padding: 4px 10px; border-radius: 999px; font-size: 12px; background: var(--surface); border: 1px solid var(--stroke); color: var(--dim); }
  .chip.on { color: var(--ink); border-color: color-mix(in srgb, #ffcf6a 60%, var(--stroke)); background: color-mix(in srgb, #ffcf6a 15%, transparent); }
  .board { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
  li { display: flex; align-items: center; gap: 10px; padding: 8px 12px; border-radius: 12px; background: var(--surface); border: 1px solid var(--stroke); }
  li.me { border-color: color-mix(in srgb, var(--accent, #b9a6ff) 60%, var(--stroke)); }
  .rank { width: 2.5ch; font-weight: 700; color: var(--dim); font-variant-numeric: tabular-nums; font-size: 12.5px; }
  .who { flex: 1; min-width: 0; display: grid; }
  .who b { font-size: 13.5px; }
  .rating { font-weight: 720; font-variant-numeric: tabular-nums; font-size: 14px; }
</style>
