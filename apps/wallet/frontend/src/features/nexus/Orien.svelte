<script lang="ts">
  import { ornText } from '../../services/market.ts';
  import { hashrate, orn, type Overview } from '../../services/explorer.ts';
  import { toUnits, plain } from '../../services/staking.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import type { Rays } from '../../services/community.ts';
  import type { Destination } from '../home/panels.ts';
  import type { MiningSession } from '../miner/session.svelte.ts';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import Spark from './Spark.svelte';

  let { kind, full, now, overview, snapshot, miner, rays, open, signedIn }: {
    kind:'network' | 'mining' | 'staking' | 'rays'; full:boolean; now:number;
    overview?: Overview; snapshot:Snapshot; miner?: MiningSession; rays?: Rays;
    open:(d:Destination) => void; signedIn:boolean;
  } = $props();
  const status = $derived(miner?.view?.status);
  const start = $derived(new Date(now).setHours(0,0,0,0)/1000);
  const rewards = $derived(snapshot.entries.filter(e => e.kind === 'mining' && e.time >= start));
  const total = $derived(plain(rewards.reduce((n,e) => n + (toUnits(e.amount) ?? 0n), 0n)));
  const until = $derived(overview && Math.ceil((overview.epoch_started + overview.epoch_seconds - now/1000)/60));
  const elapsed = $derived(overview && overview.epoch_seconds > 0
    ? Math.max(0, Math.min(1, (now / 1000 - overview.epoch_started) / overview.epoch_seconds)) : undefined);
  async function toggle() {
    if (!miner?.view) return;
    await miner.act(miner.active ? {kind:'stop'} : {kind:'start',threads:miner.view.threads});
    if (miner.error) open('Mining');
  }
</script>
{#if kind === 'network'}
  <div class="facts pairs">
    <div><small>Hashrate</small><b>{overview?.hashrate ? hashrate(overview.hashrate.per_second) : '—'}</b></div>
    <div><small>Miners past hour</small><b>{overview?.miners?.last_hour ?? '—'}</b></div>
    <div><small>Validators online</small><b>{overview ? overview.validators.filter(v => v.up).length + ' of ' + overview.validators.length : '—'}</b></div>
    <div><small>Epoch</small><b>{overview?.epoch.toLocaleString() ?? '—'}</b></div>
  </div>
  {#if full}
    <div class="line"><b>Validators</b><button class="action" onclick={() => open('Explorer')}>Open Explorer</button></div>
    {#each overview?.validators ?? [] as v}<div class="line">{v.name} <span class:gain={v.up}>{v.up ? 'Online' : 'Offline'}</span></div>{/each}
  {/if}
{:else if kind === 'staking'}
  <div class="lead"><strong>{snapshot.overview.staked ?? '—'}</strong><small>ORN staked</small></div>
  <div class="facts pairs stake">
    <div><small>Network stake</small><b>{overview?.supply ? orn(overview.supply.staked, 1) + ' ORN' : '—'}</b></div>
    <div><small>Stakers</small><b>{overview?.supply?.stakers.toLocaleString() ?? '—'}</b></div>
  </div>
  <div class="epoch">
    <div><small>Epoch {overview?.epoch.toLocaleString() ?? '—'}</small><small>Next epoch {until && until > 0 ? 'in ' + until + ' min' : '—'}</small></div>
    {#if elapsed !== undefined}<progress aria-label="Current epoch progress" value={elapsed} max="1"></progress>{/if}
  </div>
  {#if full}<div class="line"><button class="action" onclick={() => open('Staking')}>Open Staking</button></div>{/if}
{:else if kind === 'mining'}
  {#if miner?.view && status}
    <div class="lead"><strong>{miner.stale ? '—' : hashrate(miner.total)}</strong>{#if status.running}<small>{status.threads} threads</small>{/if}</div>
    {#if miner.active && miner.points.length > 1}<Spark neutral tall values={miner.points.slice(-60).map(p => p.speed)}/>{/if}
    <div class="line mining-controls">
      <div>
        <small>{miner.stale ? 'Miner unavailable' : miner.view.paused ? 'Paused' : status.running ? status.epoch !== null ? status.taken + ' shares this hour' : 'Mining' : 'Idle'}</small>
        <b>{full ? total : ornText(Number(total),undefined,4)} ORN today</b>
      </div>
      {#if miner.active || miner.view.configured}
        <button class="action" disabled={!!miner.pending || miner.stale || (!miner.active && snapshot.overview.offline)} onclick={toggle}>{#if miner.active}<Square size={11}/>Stop{:else}<Play size={12}/>Start{/if}</button>
      {:else}<button class="action" onclick={() => open('Mining')}>Set up</button>{/if}
    </div>
    {#if full}
      <div class="line"><b>Today’s mining activity</b><button class="action" onclick={() => open('Mining')}>Open Mining</button></div>
      {#each rewards as r}<div class="line">{new Date(r.time * 1000).toLocaleTimeString()} <span class="gain">+{r.amount} ORN</span></div>
      {:else}<p>No mining rewards yet today.</p>{/each}
    {/if}
  {:else}<p>Miner unavailable</p>{/if}
{:else if rays}
  <div class="lead"><strong>{rays.balance}</strong><small>Rays</small></div>
  <div class="facts pairs">
    <div><small>Today</small><b>{rays.today} Rays</b></div>
    <div><small>Pending</small><b>{rays.pending} Rays</b></div>
    <div><small>Active days</small><b>{rays.streak.filter(Boolean).length} of 7</b></div>
    <div><small>Next payout</small><b>{rays.settles ? new Date(rays.settles * 1000).toLocaleDateString(undefined,{month:'short',day:'numeric'}) : '—'}</b></div>
  </div>
  {#if full}
    {#each rays.events.slice(0,10) as e}<div class="line">{new Date(e.at * 1000).toLocaleDateString()}<span>{e.kind}</span><b>{e.rays} Rays</b></div>{/each}
  {/if}
{:else}<p>{signedIn ? 'Rays unavailable' : 'Sign in to see your Rays.'}</p>{/if}

<style>
  .epoch { margin-block:18px 4px; }
  .epoch > div { display:flex; justify-content:space-between; gap:10px; }
  progress { display:block; width:100%; height:4px; margin-top:9px; border:0; border-radius:3px; background:var(--stroke); overflow:hidden; appearance:none; }
  progress::-webkit-progress-bar { background:var(--stroke); }
  progress::-webkit-progress-value { background:var(--accent); border-radius:3px; }
  progress::-moz-progress-bar { background:var(--accent); }
  .mining-controls b { display:block; margin-top:3px; }
  .mining-controls .action { min-width:77px; }
</style>
