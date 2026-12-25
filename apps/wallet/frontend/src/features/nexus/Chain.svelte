<script lang="ts">
  import { orn, stakeOf, type Overview } from '../../services/explorer.ts';
  import type { Destination } from '../home/panels.ts';
  let {
    overview,
    kind,
    full,
    now,
    open,
  }: {
    overview?: Overview;
    kind: 'activity' | 'validators';
    full: boolean;
    now: number;
    open: (d: Destination) => void;
  } = $props();
  // One whose vote is suspended is left out. It has no weight, so ⅔ is the same without it.
  const list = $derived(overview?.validators.filter((v) => !v.suspended) ?? []);
  const online = $derived(list.filter((v) => v.up));
  const sum = (rows: typeof list) => rows.reduce((s, v) => s + BigInt(v.stake), 0n);
  const total = $derived(sum(list)),
    active = $derived(sum(online));
  const pct = (n: bigint) => (total ? (Number((n * 10000n) / total) / 100).toFixed(2) + '%' : '—');
  const margin = $derived.by(() => {
    let remaining = active,
      count = 0;
    for (const weight of online.map((v) => BigInt(v.stake)).sort((a, b) => Number(b - a))) {
      remaining -= weight;
      if (remaining * 3n <= total * 2n) break;
      count++;
    }
    return count;
  });
  const points = $derived(
    (overview?.checkpoints ?? [])
      .slice()
      .sort((a, b) => b.epoch - a.epoch)
      .slice(0, 24)
  );
  const high = $derived(Math.max(1, ...points.map((c) => c.payments)));
</script>

{#if !overview}
  <p>Waiting for Explorer…</p>
{:else if kind==='validators'}
  <div class="lead"><strong>{online.length} / {list.length}</strong><small>online</small></div>
  <div class="weights">
    {#each list as v}<span title={v.name+' · '+pct(BigInt(v.stake))} class:down={!v.up} style:flex={Number(v.stake)}></span>{/each}
  </div>
  <div class="line"><small>{pct(active)} of stake online</small>
    {#if total}<span class:gain={active*3n>total*2n} class:loss={active*3n<=total*2n}>{active*3n>total*2n?'Above ⅔':'At or below ⅔'}</span>{/if}
  </div>
  {#if full}
    <p>Additional outages before losing quorum, largest online validators first · {margin}. This estimate uses Explorer availability. Agreement shows recent checkpoints held.</p>
    {#each list as v}
      {@const staked=stakeOf(v)}
      <div class="line"><div><b>{v.known_as||v.name}</b><p>{#if staked!=null}{orn(staked,1)} ORN · {/if}{pct(BigInt(v.stake))}</p></div>
        <div><span class:gain={v.up} class:loss={!v.up}>{v.up?'Online':'Offline'}</span><p>{v.agreed}/{v.of} agreed</p></div></div>
    {/each}
  {/if}
{:else}
  <div class="lead"><strong>{points.length?points.reduce((n,p)=>n+p.payments,0).toLocaleString():'—'}</strong><small>payments · {points.length} checkpoints</small></div>
  <div class="bars">
    {#each points.slice().reverse() as p (p.epoch)}
      <span style:height={Math.max(2,p.payments*100/high)+'%'} title={'Epoch '+p.epoch+' · '+p.payments+' payments'}></span>
    {/each}
  </div>
  <div class="line"><b>Epoch {overview.epoch}</b><small>{Math.max(0,Math.ceil((overview.epoch_started+overview.epoch_seconds-now/1000)/60))} min remaining</small></div>
  {#if full}{#each points as p}
    <div class="line"><b>#{p.epoch}</b><small>{new Date(p.time*1000).toLocaleString()}</small><span>{p.payments} payments</span></div>
  {/each}{/if}
{/if}
{#if full}<button class="action" onclick={()=>open('Explorer')}>Open Explorer</button>{/if}

<style>
  .weights,.bars{display:flex;gap:3px;height:10px;margin-top:17px;border-radius:6px;overflow:hidden}
  .weights span{background:var(--good)}
  .weights span.down{background:var(--danger,#ee826f)}
  .bars{height:76px;align-items:end}
  .bars span{flex:1;border-radius:3px;background:var(--accent);transition:height .5s}
  .line p{margin:3px 0}
</style>
