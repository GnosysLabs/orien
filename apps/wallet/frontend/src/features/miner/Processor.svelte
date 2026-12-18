<script lang="ts">
  import Gauge from '@lucide/svelte/icons/gauge';
  import { display } from '../../preferences.svelte.ts';
  import { hashrate } from '../../services/explorer.ts';
  import type { MinerView } from '../../services/miner.ts';
  import type { MiningSession } from './session.svelte.ts';

  let { miner, view, offline, sameWallet }: {
    miner: MiningSession; view: MinerView; offline: boolean; sameWallet: boolean;
  } = $props();
  const { t } = display();
  const id = $props.id();
  const s = $derived(view.status);
  const bench = $derived(s.bench);
  const sweet = $derived(view.sweet);
  const pages = $derived(view.pages);
  const blocked = $derived(!!miner.pending || miner.stale);
  const restart = $derived(pages?.ready && s.running && !s.preparing && s.tries_per_second && !s.light && !s.large_pages);
  let draft = $state<number>();
  const threads = $derived(draft ?? (bench?.threads || (s.running && s.threads) || view.threads));
  const at = (value: number) => (s.cores === 1 ? 100 : (value - 1) / (s.cores - 1) * 100) + '%';
  const minutes = $derived(Math.max(1, Math.round(Math.min(6, s.cores) * (view.on_battery === undefined ? 17 : 32) / 60)));

  async function save(value: number) {
    await miner.act({ kind: 'set', threads: value });
    draft = undefined;
  }
</script>

<section>
  <label for={id}>{t('Processor')} <strong>{threads} / {s.cores}</strong></label>
  <input type="range" {id} min="1" max={s.cores} step="1" value={threads}
    class:tuned={!!sweet} style:--spot={at(sweet?.threads ?? s.cores)} style:--level={at(threads)}
    disabled={blocked || !!bench || s.cores <= 1} oninput={e => draft = e.currentTarget.valueAsNumber}
    onchange={e => save(e.currentTarget.valueAsNumber)} onpointercancel={() => draft = undefined} onblur={() => draft = undefined}/>
  {#if sweet}
    <div class="legend">
      <span>{t('Cooler, fewer shares')}</span><span>{t('More heat, no more ORN')}</span>
    </div>
  {/if}
  {#if view.on_battery !== undefined}
    <label class="charge">{t('Only while charging')}
      <input type="checkbox" checked={!view.on_battery} disabled={blocked}
        onchange={e => miner.act({ kind: 'battery', on: !e.currentTarget.checked })}/>
    </label>
  {/if}
  <div class="tuning">
    <h2><Gauge size={15}/>
      {#if bench}{t('Benchmarking…')}
      {:else if sweet}{t('Sweet spot')} · {sweet.threads} / {s.cores}
      {:else}{t('Find your sweet spot')}{/if}
    </h2>
    {#if bench}
      {#if bench.step}
        <p>{bench.step} / {bench.steps} · {t('Cores in use')} {bench.threads}. Shares found still count.</p>
      {:else}<p>{t('Waiting for mining to get going.')}</p>{/if}
      <progress value={bench.step} max={bench.steps} aria-label={t('Benchmark')}></progress>
      <p>Cancel to keep mining at your previous setting.</p>
    {:else if sweet}
      <p>{hashrate(sweet.tries_per_second)} · More cores add heat with little gain.</p>
    {:else}
      <p>Try several core counts to find the lowest one near full speed. About {minutes} min once mining starts. The fans may spin up.</p>
    {/if}
    {#if !bench && !miner.active}<p>Benchmark starts mining and leaves it running.</p>{/if}
    <button class="action" disabled={blocked || (!bench && (!!view.paused || (!s.running && offline)))}
      onclick={() => miner.act(bench ? { kind: 'cancel' } : { kind: 'benchmark', threads, start: !s.running })}>
      {bench ? t('Cancel') : t(sweet ? 'Benchmark again' : 'Benchmark')}
    </button>
  </div>
  {#if pages?.supported && (!pages.ready || restart)}
    <div class="tuning">
      {#if pages.sign_out}
        <h2>{t('Sign out to finish')}</h2>
        <p>Sign out of Windows and back in to enable large pages.</p>
      {:else if restart}
        <h2>{t('Large pages')}</h2>
        <p>Restart mining to use large pages. If memory is busy, restart the computer first.</p>
        <button class="action" disabled={blocked || !!bench || !sameWallet || offline}
          onclick={() => miner.act({ kind: 'restart' })}>{t('Restart mining')}</button>
      {:else}
        <h2>{t('Make mining faster')}</h2>
        <p>{pages.windows ? 'Large pages need administrator approval and a Windows sign-out.'
          : 'Reserve about 2.4 GB for large pages. Linux will ask for administrator approval.'}</p>
        <button class="action" disabled={blocked || !!bench} onclick={() => miner.act({ kind: 'pages' })}>{t('Set up')}</button>
      {/if}
    </div>
  {/if}
</section>

<style>
  section { min-width: 0; }
  label, h2 { font-size: 13px; color: var(--ink); display: flex; align-items: center; justify-content: space-between; font-weight: 520; }
  strong { font-weight: 490; color: var(--quiet); }
  section { --cool: #6fa8ff; --warm: #f2a35e; --hot: #ec6a4c; } /* cool and warm match v1 (ui/index.html) */
  input[type="range"] {
    width: 100%; height: 22px; margin-top: 12px; cursor: pointer; border-radius: 3px;
    background: linear-gradient(to right, var(--accent) var(--level), var(--selected) var(--level)) center / 100% 5px no-repeat;
  }
  /* Cool blue at one core, green at the sweet spot, then orange to red as more cores only add heat.
     Past the thumb the same colours show faintly through the track. */
  input.tuned {
    background: linear-gradient(to right, transparent var(--level), color-mix(in srgb, var(--selected) 72%, transparent) var(--level)) center / 100% 5px no-repeat,
      linear-gradient(to right, var(--cool), var(--good) var(--spot), var(--warm), var(--hot)) center / 100% 5px no-repeat;
  }
  input:disabled { opacity: .7; cursor: default; }
  input::-webkit-slider-thumb { appearance: none; background: var(--ink); height: 15px; width: 15px; border-radius: 50%; }
  input::-moz-range-thumb { border: 0; background: var(--ink); height: 15px; width: 15px; border-radius: 50%; }
  .legend { display: flex; justify-content: space-between; gap: 9px; color: var(--dim); font-size: 11px; margin-top: 3px; }
  .legend span::before { content: ''; display: inline-block; width: 6px; height: 6px; background: var(--cool); border-radius: 50%; margin-right: 5px; }
  .legend span + span::before { background: var(--hot); }
  .charge { margin-top: 12px; }
  input[type=checkbox] { appearance: auto; }
  .tuning { margin-top: 20px; padding-top: 18px; border-top: 1px solid var(--stroke); }
  h2 { gap: 7px; justify-content: flex-start; }
  p { margin-top: 7px; color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  progress { width: 100%; accent-color: var(--accent); margin-top: 8px; }
  button { margin-top: 12px; }
</style>
