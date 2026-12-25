<script lang="ts">
  import { onMount } from 'svelte';
  import Monitor from '@lucide/svelte/icons/monitor';
  import Server from '@lucide/svelte/icons/server';
  import Sliders from '@lucide/svelte/icons/sliders-horizontal';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import type { ActivityEntry, Snapshot } from '../../services/wallet.ts';
  import { hashrate } from '../../services/explorer.ts';
  import { speed } from '../../services/miner.ts';
  import type { MiningSession } from '../miner/session.svelte.ts';
  import SpeedChart from '../miner/SpeedChart.svelte';

  let { miner, snapshot, rewards, total, toggle, settings, manageRigs }: {
    miner: MiningSession; snapshot: Snapshot; rewards: ActivityEntry[]; total: string;
    toggle: () => void; settings: () => void; manageRigs: () => void;
  } = $props();
  const status = $derived(miner.view?.status);
  const rows = $derived([...miner.rows].sort((a,b) =>
    Number(b.id === miner.fleet?.this) - Number(a.id === miner.fleet?.this) ||
    Number(b.mining) - Number(a.mining) || Number(b.online) - Number(a.online)));
  const count = $derived(rows.length + Number(miner.missingLocal));
  const active = $derived(rows.filter(r => r.mining).length + Number(miner.missingLocal));
  const systems: Record<string,string> = {macos:'Mac', windows:'Windows', linux:'Linux', android:'Android', ios:'iPhone'};
  const seen = (at:number) => new Date(at*1000).toLocaleString(undefined, {month:'short', day:'numeric', hour:'numeric', minute:'2-digit'});
  onMount(() => {
    const current = miner;
    current.rigsOpen = true;
    void current.loadRigs(false, true);
    void current.refresh();
    return () => current.closeRigs();
  });
</script>

<div class="summary">
  <div><small>Total hashrate</small><strong>{!miner.ready || (miner.stale && !rows.length) ? '—' : hashrate(miner.total)}</strong></div>
  <div><small>Rigs mining</small><strong>{miner.ready ? active : '—'}{#if miner.ready && count}<span>of {count}</span>{/if}</strong></div>
  <div><small>Wallet rewards today</small><strong>{total}<span>ORN</span></strong></div>
</div>
<div class="line heading">
  <h2>Your rigs</h2>
  <button class="action" onclick={manageRigs}>Manage rigs <ChevronRight size={14}/></button>
</div>
{#if miner.rigError || miner.view?.report_error}
  <div class="line"><small role="status">Rig readings may be out of date.</small>
    <button class="action" disabled={miner.listing} onclick={() => miner.loadRigs(false)}>Retry</button></div>
{/if}
{#if rows.length || miner.missingLocal}
  <div class="rigs">
    <div class="rig labels"><small>Machine</small><small>Status</small><small>Threads</small><small>Hashrate</small></div>
    {#snippet machine(name:string, note:string, local:boolean, online:boolean, mining:boolean, threads:number, rate:number)}
      <div class="rig">
        <div class="identity">
          {#if local}<Monitor size={17}/>{:else}<Server size={17}/>{/if}
          <div><b>{name}</b><small>{note}</small></div>
        </div>
        <span class="state" class:gain={mining}><i></i>{mining ? 'Mining' : online ? 'Idle' : 'Offline'}</span>
        <span>{mining ? threads : '—'}</span>
        <b>{mining ? hashrate(rate) : '—'}</b>
      </div>
    {/snippet}
    {#if miner.missingLocal && status}
      {@render machine('This computer', 'Local miner', true, true, true, status.threads, speed(status))}
    {/if}
    {#each rows as rig (rig.id)}
      {@const local = rig.id === miner.fleet?.this}
      {@const system = systems[rig.system?.split('-')[0] ?? ''] ?? rig.system ?? (rig.kind === 'rig' ? 'Miner' : 'Wallet')}
      {@const note = !rig.online ? rig.last_seen ? 'Last seen ' + seen(rig.last_seen) : 'Awaiting first report'
        : local && rig.name !== 'This computer' ? 'This computer · ' + system : system}
      {@render machine(rig.name, note, local, rig.online, rig.mining, rig.threads, rig.tries_per_second)}
    {/each}
  </div>
{/if}
{#if miner.fleet === null}
  <p>Sign in to ORIEN Network to see your other rigs.</p>
{:else if !rows.length && !miner.missingLocal && !miner.rigError}
  <p>{miner.listing ? 'Checking rigs…' : 'No rigs reporting yet. Open Manage rigs to connect a machine.'}</p>
{/if}

<div class="lower">
  <section>
    <div class="line heading">
      <h2>This computer</h2>
      <button class="icon" aria-label="Mining settings" title="Mining settings" onclick={settings}><Sliders size={16}/></button>
    </div>
    {#if miner.view && status && !miner.stale}
      <div class="line controls">
        <div>
          <b>{hashrate(speed(status))}</b>
          <small>{miner.view.paused ? 'Paused' : status.preparing ? 'Preparing' : !status.running ? 'Idle'
            : status.threads + ' threads' + (status.epoch !== null ? ' · ' + status.taken + ' shares this hour' : '')}</small>
        </div>
        {#if miner.active || miner.view.configured}
          <button class="action" disabled={!!miner.pending || (!miner.active && snapshot.overview.offline)} onclick={toggle}>
            {#if miner.active}<Square size={11}/>Stop{:else}<Play size={12}/>Start{/if}
          </button>
        {:else}<button class="action" onclick={settings}>Set up</button>{/if}
      </div>
      {#if miner.active || miner.points.some(p => p.speed > 0)}
        <SpeedChart points={miner.points} now={miner.now} active={miner.active}/>
      {/if}
    {:else}
      <div class="line"><small>Local miner unavailable</small><button class="action" onclick={() => miner.refresh()}>Retry</button></div>
    {/if}
  </section>
  <section>
    <div class="line heading"><h2>Today’s rewards</h2><small>{snapshot.walletName ?? 'Selected wallet'}</small></div>
    {#each rewards as reward}
      <div class="line reward"><small>{new Date(reward.time*1000).toLocaleTimeString()}</small><b>+{reward.amount} ORN</b></div>
    {:else}<p>No mining rewards received today.</p>{/each}
  </section>
</div>

<style>
  .summary { display:grid; grid-template-columns:1fr 1fr 1.2fr; padding:4px 0 22px; border-bottom:1px solid var(--stroke); }
  .summary > div + div { border-left:1px solid var(--nx-rule); padding-left:var(--pad); }
  .summary strong { display:block; margin-top:5px; font-size:clamp(20px,2.2vw,30px); font-weight:540; letter-spacing:-.035em; overflow-wrap:anywhere; }
  .summary span { margin-left:7px; font-size:15px; color:var(--dim); letter-spacing:0; }
  h2 { font-size:15px; font-weight:590; letter-spacing:-.015em; margin:0; }
  .heading { min-height:60px; }
  .rigs { border:1px solid var(--stroke); border-radius:12px; overflow:hidden; }
  .rig { display:grid; align-items:center; grid-template-columns:minmax(0,1fr) 19% 13% 22%; padding:12px 16px; column-gap:10px; }
  .rig + .rig { border-top:1px solid var(--nx-rule); }
  .labels { padding-block:9px; background:var(--surface); }
  .rig > :nth-child(n+3) { text-align:right; }
  .identity, .state { display:flex; align-items:center; gap:12px; color:var(--dim); }
  .identity :global(svg) { flex-shrink:0; color:var(--accent); }
  .identity div, .heading small { overflow-wrap:anywhere; }
  .identity small, .controls small { display:block; margin-top:3px; }
  .state { gap:7px; font-size:12px; }
  i { width:6px; height:6px; background:currentColor; border-radius:50%; }
  .lower { display:grid; grid-template-columns:minmax(0,1.35fr) minmax(0,1fr); gap:calc(2 * var(--pad)); margin-top:10px; }
  .controls { padding:12px 0 17px; }
  .controls b { font-size:20px; letter-spacing:-.025em; }
  .reward b { color:var(--good); }
  @container (max-width:720px) {
    .lower { grid-template-columns:1fr; gap:12px; }
    .rig { padding-inline:10px; }
    .summary > div + div { padding-left:12px; }
  }
</style>
