<script lang="ts">
  import { onMount } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Clock from '@lucide/svelte/icons/clock';
  import X from '@lucide/svelte/icons/x';
  import Toast from '../components/Toast.svelte';
  import { engineText } from '../features/exchange/engine.ts';
  import { progressOf, stateLabel, triedLine, type PartState } from '../features/settings/ai.ts';
  import { display } from '../preferences.svelte.ts';
  import type { AskHost, Progress } from '../services/ai.ts';

  /**
   * What the person allowed an AI app to do, from their yes until all of it is through: how many
   * changes are done, which one is being made, and on opening it each one with why it wasn't made,
   * if so. On every page, as placing a dozen orders takes a few minutes. Goes away by itself once
   * all went well; one that didn't stays until it is closed.
   */
  let { host }: { host: Pick<AskHost, 'progress'> } = $props();
  const view = display();
  const { t, tr, format } = view;
  const EVERY = 800, STAYS = 7000;
  /** An order still not on the order book after this is followed on the Exchange page. */
  const LISTS = 180_000;

  let all = $state.raw<Progress[]>([]);
  let closed = $state.raw<readonly number[]>([]);
  let opened = $state.raw<Readonly<Record<number, boolean>>>({});
  // Under the pointer it doesn't go away.
  let over = $state(false);
  const shown = $derived(all.filter(item => !closed.includes(item.id)));

  let alive = true, looking = false, first = true;
  const ends = new Map<number, number>(), placed = new Map<number, number>();
  const pause = (ms: number) => new Promise<void>(done => setTimeout(done, ms));
  const close = (id: number) => { closed = [...closed, id]; };

  /** Follows what was allowed until nothing is left to show. Called with each yes. */
  export async function look() {
    if (looking) return;
    looking = true;
    try {
      // The native side takes the yes a moment before it has anything to tell.
      for (let quiet = 0; alive && quiet < 5; await pause(EVERY)) {
        const next = await host.progress().catch(() => undefined);
        if (!alive) break;
        if (!next) { quiet++; continue; }
        // What was over before this window opened is old news.
        if (first) closed = next.filter(item => progressOf(item).over).map(item => item.id);
        first = false;
        all = next;
        const now = performance.now();
        for (const item of shown) {
          const state = progressOf(item);
          if (state.placed && !placed.has(item.id)) placed.set(item.id, now);
          if (!state.over && !(now - (placed.get(item.id) ?? now) > LISTS)) continue;
          if (over || state.not || opened[item.id]) ends.delete(item.id);
          else if (!ends.has(item.id)) ends.set(item.id, now);
          else if (now - ends.get(item.id)! > STAYS) close(item.id);
        }
        quiet = shown.some(item => !progressOf(item).over || ends.has(item.id)) || over ? 0 : quiet + 1;
      }
    } finally { looking = false; }
  }
  function toggle(id: number, open: boolean) {
    opened = { ...opened, [id]: !open };
    void look();
  }
  onMount(() => { void look(); return () => { alive = false; }; });
</script>

{#snippet sign(state: PartState)}
  <span class="sign {state}" aria-hidden="true">
    {#if state === 'done'}<Check size={14}/>{:else if state === 'not'}<CircleAlert size={14}/>{:else if state === 'waiting'}<Clock size={13}/>{:else}<i></i>{/if}
  </span>
{/snippet}

{#if shown.length}
  <Toast edge="bottom">
    <div class="all" role="presentation" onpointerenter={() => over = true} onpointerleave={() => { over = false; void look(); }}>
      {#each shown as item (item.id)}
        {@const state = progressOf(item)}
        {@const open = opened[item.id] ?? state.not > 0}
        {@const [only] = item.parts}
        <section aria-label={tr(item.app)}>
          {#if open}
            <ul>
              {#each item.parts as part}
                <li class={part.state}>
                  {@render sign(part.state)}
                  <span class="what">{triedLine(part.act, view)}{#if part.why}<small>{engineText(part.why, view)}</small>{/if}</span>
                  {#if part.state !== 'done' && !part.why}<small class="state">{t(stateLabel(part.state))}</small>{/if}
                </li>
              {/each}
            </ul>
          {/if}
          <div class="bar">
            {@render sign(state.not && state.over ? 'not' : state.over ? 'done' : 'doing')}
            <span class="txt" role="status">
              <b>{tr(item.app)} · {state.all > 1 ? format('{0} of {1} done', state.done, state.all)
                : t(stateLabel(only?.state ?? 'done'))}{#if state.all > 1 && state.not}<em>{format('{0} not done', state.not)}</em>{/if}</b>
              {#if state.now && !open}<small>{state.all > 1 && state.now.state === 'listing' ? t('Going on the order book') + ' · ' : ''}{triedLine(state.now.act, view)}</small>{/if}
            </span>
            <button class="icon" class:open aria-expanded={open} aria-label={t(open ? 'Hide details' : 'Show details')} title={t(open ? 'Hide details' : 'Show details')} onclick={() => toggle(item.id, open)}><ChevronDown size={16}/></button>
            <button class="icon" aria-label={t('Close')} title={t('Close')} onclick={() => close(item.id)}><X size={15}/></button>
          </div>
          <div class="track" aria-hidden="true"><span class:bad={state.not > 0} style:width={(state.done + state.not) / state.all * 100 + '%'}></span></div>
        </section>
      {/each}
    </div>
  </Toast>
{/if}

<style>
  .all { display: grid; gap: 10px; width: min(460px, calc(100vw - 32px)); }
  section { overflow: hidden; border: 1px solid var(--stroke); border-radius: 12px; background: var(--background); color: var(--ink); box-shadow: 0 14px 40px #0007; }
  .bar { display: flex; align-items: center; gap: 12px; min-height: 54px; padding: 8px 8px 8px 16px; }
  .txt { flex: 1; min-width: 0; display: grid; gap: 2px; }
  b { font-size: 13.5px; font-weight: 560; line-height: 1.35; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  em { margin-left: 10px; font-style: normal; color: var(--danger, #e5675d); }
  small { font-size: 12px; line-height: 1.4; color: var(--dim); }
  .txt small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .icon { flex: none; margin: 0; }
  .icon :global(svg) { transition: transform .15s; }
  /* It opens upwards. */
  .icon[aria-expanded=false] :global(svg) { transform: rotate(180deg); }
  .track { height: 2px; background: var(--divider); }
  .track span { display: block; height: 100%; background: var(--accent); transition: width .3s; }
  .track .bad { background: var(--danger, #e5675d); }
  ul { max-height: min(46vh, 420px); overflow-y: auto; margin: 0; padding: 0; list-style: none; border-bottom: 1px solid var(--divider); }
  li { display: flex; align-items: flex-start; gap: 12px; padding: 9px 16px; font-size: 13px; line-height: 1.45; }
  li + li { border-top: 1px solid var(--divider); }
  li.waiting, li.done { color: var(--quiet); }
  .what { flex: 1; min-width: 0; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .what small { display: block; color: var(--danger, #e5675d); }
  .state { flex: none; max-width: 45%; text-align: right; line-height: 1.6; }
  .sign { flex: none; display: grid; place-items: center; width: 16px; height: 19px; color: var(--dim); }
  .sign.done { color: var(--good); }
  .sign.not { color: var(--danger, #e5675d); }
  i { box-sizing: border-box; width: 12px; height: 12px; border: 1.5px solid var(--stroke); border-top-color: var(--accent); border-right-color: var(--quiet); border-radius: 50%; }
  @media (prefers-reduced-motion: no-preference) { i { animation: turn 1.1s linear infinite; } }
  @keyframes turn { to { transform: rotate(360deg); } }
</style>
