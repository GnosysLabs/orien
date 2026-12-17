<script module lang="ts">
  type Check = { time: number; ms: number | null };
  const history = new WeakMap<import('./session.svelte.ts').NexusSession, Check[]>();
</script>
<script lang="ts">
  import { onMount } from 'svelte';
  import { read } from './live.svelte.ts';
  import type { NexusSession } from './session.svelte.ts';

  let { session, kind, full }: { session: NexusSession; kind: 'system' | 'internet'; full: boolean } = $props();
  type Stats = {
    cpu: number | null;
    memory: number;
    total: number;
    space: number | null;
    free: number | null;
    down: number | null;
    up: number | null;
  };
  let checks = $state.raw<Check[]>([]);
  let stats = $state.raw<Stats>();
  let failed = $state(false);
  let waiting = $state(false);
  const last = $derived(checks[checks.length - 1]);
  const good = $derived(checks.filter((c) => c.ms != null));
  const peak = $derived(Math.max(1, ...good.map((c) => c.ms!)));
  const size = (n: number) =>
    n >= 1e9 ? (n / 1e9).toFixed(1) + ' GB' : n >= 1e6 ? (n / 1e6).toFixed(1) + ' MB' : Math.round(n / 1e3) + ' KB';
  const rate = (n: number | null) => (n == null ? '—' : size(n) + '/s');
  let closed = false;
  async function check() {
    if (document.hidden || waiting || closed) return;
    waiting = true;
    const local = kind === 'system';
    let ms: number | null = null;
    try {
      if (local) stats = await read<Stats>(session, { kind: 'system' });
      else ms = await read<number>(session, { kind: 'ping' });
      failed = false;
    } catch {
      failed = true;
    } finally {
      if (!local && !closed) {
        checks = [...checks.slice(-59), { time: Date.now(), ms }];
        history.set(session, checks);
      }
      waiting = false;
    }
  }
  onMount(() => {
    checks = history.get(session) ?? [];
    function sample() {
      if (kind === 'system' || Date.now() - (last?.time ?? 0) >= 30000) void check();
    }
    sample();
    const timer = setInterval(sample, kind === 'system' ? 3000 : 5000);
    document.addEventListener('visibilitychange', sample);
    return () => {
      closed = true;
      clearInterval(timer);
      document.removeEventListener('visibilitychange', sample);
    };
  });
</script>

{#snippet gauge(name:string,percent:number|null,detail:string)}
  <div class="meter">
    <b>{name}</b>
    <progress max="100" value={percent??0} aria-label={name}></progress>
    <span>{percent==null?'—':Math.round(percent)+'%'}</span>
  </div>
  {#if full && detail}<small>{detail}</small>{/if}
{/snippet}
{#if kind==='system'}
  {#if stats}
    {@render gauge('CPU',stats.cpu,'')}
    {@render gauge('Memory',100*stats.memory/stats.total,size(stats.memory)+' of '+size(stats.total))}
    {#if stats.space && stats.free!=null}
      {@render gauge('Disk',100*(1-stats.free/stats.space),size(stats.free)+' free of '+size(stats.space))}
    {/if}
    <div class="line"><small>↓ {rate(stats.down)}</small><small>↑ {rate(stats.up)}</small></div>
  {:else if !failed}<p>Sampling system…</p>{/if}
  {#if failed}<p>System readings unavailable</p>{/if}
  {#if full}<small>All network interfaces · Samples every 3 seconds while Nexus is visible</small>{/if}
{:else}
  <div class="lead"><strong>{!last?'Checking…':last.ms==null?'Unreachable':last.ms+' ms'}</strong><small>orien.network</small></div>
  <div class="bars">
    {#each checks as c}
      <i class:miss={c.ms==null} style:height={c.ms==null?'100%':Math.max(5,100*c.ms/peak)+'%'} title={new Date(c.time).toLocaleTimeString()+' · '+(c.ms==null?'Failed':c.ms+' ms')}></i>
    {/each}
  </div>
  <div class="line"><small>{good.length} of {checks.length} checks passed</small>
    {#if good.length}<small>Avg {Math.round(good.reduce((a,b)=>a+b.ms!,0)/good.length)} ms</small>{/if}
  </div>
  {#if full}
    <p>HTTPS response time to orien.network, including connection setup. A failed check can mean the site is down. Keeps the last 60 checks while Nexus is open.</p>
    <button class="action" disabled={waiting} onclick={check}>Check now</button>
    {#each checks.slice().reverse() as c}<div class="line"><small>{new Date(c.time).toLocaleTimeString()}</small>{c.ms==null?'Failed':c.ms+' ms'}</div>{/each}
  {/if}
{/if}

<style>
  .meter{display:grid;grid-template-columns:62px 1fr 42px;align-items:center;gap:10px;margin:14px 0 6px;text-align:right}
  .meter b{text-align:left}
  progress{accent-color:var(--accent);width:100%;min-width:0;height:8px}
  .bars{display:flex;gap:3px;align-items:end;height:64px;margin-top:12px;border-bottom:1px solid var(--stroke)}
  i{flex:1;max-width:15px;background:var(--good);border-radius:3px}
  i.miss{background:var(--danger,#ea726f)}
</style>
